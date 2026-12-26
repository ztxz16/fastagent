use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

type DeltaSink = Box<dyn Fn(&str) + Send + Sync>;
pub enum StreamInfo {
    Started(Usage),
    Tool(Value),
}
pub(crate) type ProgressSink<'a> = dyn Fn(StreamInfo) + Send + Sync + 'a;
pub struct Client {
    url: String,
    key: Option<String>,
    session: String,
    http: ureq::Agent,
    model: String,
    temperature: f64,
    stop_sequences: Vec<String>,
    stream: Option<DeltaSink>,
    counter: Option<DeltaSink>,
    progress: Option<Box<ProgressSink<'static>>>,
}

pub struct Reply {
    pub message: Value,
    pub reason: String,
    pub usage: Usage,
    pub http_ms: u64,
    pub retries: u32,
}

/// The agent ran out of time before dispatch, with no in-flight request.
/// Transport failures after dispatch cannot make this guarantee.
#[derive(Debug)]
pub(crate) struct NoTimeToSend;

impl std::fmt::Display for NoTimeToSend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("model deadline reached before dispatch")
    }
}
impl std::error::Error for NoTimeToSend {}

#[derive(Default, Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Usage {
    pub input: u64,
    pub cached: u64,
    pub output: u64,
}

impl Usage {
    pub fn parse(u: &Value) -> Result<Self> {
        let cached = u["cache_read_input_tokens"].as_u64().unwrap_or(0);
        let input = u["input_tokens"]
            .as_u64()
            .context("missing usage.input_tokens")?
            .checked_add(cached)
            .and_then(|n| n.checked_add(u["cache_creation_input_tokens"].as_u64().unwrap_or(0)))
            .context("invalid input usage")?;
        let output = u["output_tokens"]
            .as_u64()
            .context("missing usage.output_tokens")?;
        Ok(Self {
            input,
            cached,
            output,
        })
    }
    pub fn accumulate(&mut self, other: Self) {
        self.input = self.input.saturating_add(other.input);
        self.cached = self.cached.saturating_add(other.cached);
        self.output = self.output.saturating_add(other.output);
    }
}

pub fn validate_base(base: &str) -> Result<()> {
    let host = base
        .strip_prefix("https://")
        .or_else(|| base.strip_prefix("http://"));
    ensure!(
        host.is_some_and(|s| !s.is_empty() && !s.starts_with('/'))
            && !base.contains(['?', '#', '@'])
            && !base.contains(char::is_whitespace),
        "use a plain HTTP(S) API base URL without credentials"
    );
    Ok(())
}

impl Client {
    pub fn new(base: &str, model: &str, session: String, temperature: f64) -> Result<Self> {
        validate_base(base)?;
        let base = base.trim_end_matches('/');
        let key = std::env::var("FASTAGENT_API_KEY")
            .or_else(|_| std::env::var("NAIVEAGENT_API_KEY"))
            .ok()
            .filter(|k| !k.is_empty());
        if key.is_some() {
            ensure!(
                base.starts_with("https://")
                    || base.starts_with("http://127.0.0.1:")
                    || base.starts_with("http://localhost:"),
                "use HTTPS for API keys"
            );
        }
        let url = if base.ends_with("/v1") {
            format!("{base}/messages")
        } else {
            format!("{base}/v1/messages")
        };
        let http = ureq::Agent::config_builder()
            .proxy(None)
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_secs(12)))
            .build()
            .into();
        Ok(Self {
            model: model.into(),
            key,
            session,
            http,
            url,
            temperature,
            stop_sequences: Vec::new(),
            stream: None,
            counter: None,
            progress: None,
        })
    }
    /// Opt in only for servers known to support Messages stop sequences.
    pub fn guard_blank_loops(mut self, on: bool) -> Self {
        if on {
            self.stop_sequences = vec!["\n ".repeat(12), "\n".repeat(24), "\n  ".repeat(12)];
        }
        self
    }
    pub fn streaming(mut self, emit: impl Fn(&str) + Send + Sync + 'static) -> Self {
        self.stream = Some(Box::new(emit));
        self
    }
    /// Private in-process token accounting. Fragments may include reasoning and tool
    /// arguments. Never log, persist or forward them to a display.
    pub fn count_stream(mut self, count: impl Fn(&str) + Send + Sync + 'static) -> Self {
        self.counter = Some(Box::new(count));
        self
    }
    /// Receive display-only previews, never executable tool requests.
    pub fn stream_info(mut self, progress: impl Fn(StreamInfo) + Send + Sync + 'static) -> Self {
        self.progress = Some(Box::new(progress));
        self
    }
}

/// Isolated, turn-scoped controller. Its available actions can change after each step.
pub trait Browser {
    fn schema(&self) -> Value;
    fn act(&self, input: &Value) -> Result<(String, Option<Value>)>;
}
pub trait Provider {
    /// Opt-in host tools. Media bytes never enter the text model's context.
    fn media_tools(&self) -> &[Value] {
        &[]
    }
    fn media_call(
        &self,
        _name: &str,
        _input: &Value,
        _deadline: Instant,
    ) -> Result<(String, Value)> {
        bail!("Media tools unavailable")
    }
    /// Dedicated browser commands must never acquire project tools, even after a failure.
    fn browser_only(&self) -> bool {
        false
    }
    fn browser(&self) -> Option<&dyn Browser> {
        None
    }
    /// Preserve signed reasoning blocks unless the serving backend accepts
    /// just the public messages and tool history.
    fn replay_thinking(&self) -> bool {
        true
    }
    fn has_project_guidance(&self) -> bool {
        false
    }
    /// Only the Studio provider may expose public search.
    fn search_enabled(&self) -> bool {
        false
    }
    fn search_required(&self) -> bool {
        false
    }
    fn web_search(&self, _query: &str) -> Result<String> {
        bail!("Web search is disabled")
    }
    fn interactive(&self) -> bool {
        false
    }
    fn observe(&self, _event: Value) {}
    fn generate(
        &self,
        system: &str,
        tools: &Value,
        messages: &[Value],
        max: u64,
        effort: &str,
        deadline: Instant,
    ) -> Result<Reply>;
}

impl Provider for Client {
    fn generate(
        &self,
        system: &str,
        tools: &Value,
        messages: &[Value],
        max: u64,
        effort: &str,
        deadline: Instant,
    ) -> Result<Reply> {
        #[derive(serde::Serialize)]
        struct Request<'a> {
            model: &'a str,
            system: &'a str,
            tools: &'a Value,
            messages: &'a [Value],
            max_tokens: u64,
            temperature: f64,
            top_p: f64,
            stream: bool,
            #[serde(skip_serializing_if = "<[String]>::is_empty")]
            stop_sequences: &'a [String],
            #[serde(skip_serializing_if = "Option::is_none")]
            output_config: Option<Value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            thinking: Option<Value>,
        }
        let request = serde_json::to_vec(&Request {
            model: &self.model,
            system,
            tools,
            messages,
            max_tokens: max,
            temperature: self.temperature,
            top_p: 0.95,
            stream: self.stream.is_some(),
            stop_sequences: &self.stop_sequences,
            // Both NaiveSglang and Naive Infer accept Messages controls. The
            // former silently ignores top-level OpenAI and template fields.
            thinking: (effort == "off").then(|| json!({"type":"disabled"})),
            output_config: match effort {
                "off" | "default" => None,
                mode => Some(json!({"effort":mode})),
            },
        })?;
        let timer = Instant::now();
        let mut retry = 0;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.as_millis() <= 100 {
                if retry == 0 {
                    return Err(NoTimeToSend.into());
                }
                // A previous attempt already left the client.
                bail!("model deadline reached after a transient response");
            }
            let mut req = self
                .http
                .post(&self.url)
                .header("content-type", "application/json")
                .header("anthropic-version", "2023-06-01")
                .header("x-session-id", &self.session);
            if let Some(key) = &self.key {
                req = req.header("x-api-key", key);
            }
            let resp = req
                .config()
                .timeout_global(Some(left.min(Duration::from_secs(300))))
                .build()
                .send(&request[..]);
            // Do not retry uncertain tool execution, only explicit transient HTTP failures.
            let mut r = resp.context("Messages transport error")?;
            let status = r.status().as_u16();
            if matches!(status, 429 | 502 | 503 | 504) && retry < 2 && left.as_secs() > 4 {
                retry += 1;
                std::thread::sleep(Duration::from_millis(500 * retry as u64));
                continue;
            }
            if status == 200
                && let Some(emit) = &self.stream
                && !r
                    .headers()
                    .get("content-type")
                    .and_then(|h| h.to_str().ok())
                    .unwrap_or_default()
                    .contains("application/json")
            {
                use std::io::{BufReader, Read};
                let reader = BufReader::new(r.body_mut().as_reader().take(8 * 1024 * 1024));
                let mut reply = crate::stream::read(
                    reader,
                    emit,
                    self.progress.as_deref(),
                    self.counter.as_deref().map(|f| f as &dyn Fn(&str)),
                )?;
                reply.http_ms = timer.elapsed().as_millis() as u64;
                reply.retries = retry;
                return Ok(reply);
            }
            let bytes = r
                .body_mut()
                .with_config()
                .limit(8 * 1024 * 1024)
                .read_to_vec()?;
            if status != 200 {
                let body: Value = serde_json::from_slice(&bytes).unwrap_or_default();
                let kind = body["error"]["type"].as_str().unwrap_or("unknown");
                bail!("Messages HTTP {status} ({kind})");
            }
            let mut obj: Value =
                serde_json::from_slice(&bytes).context("invalid Messages reply")?;
            let usage = Usage::parse(&obj["usage"])?;
            let content = obj["content"].take();
            ensure!(content.is_array(), "missing content array");
            if let Some(emit) = &self.stream {
                for block in content.as_array().unwrap() {
                    if block["type"] == "text"
                        && let Some(text) = block["text"].as_str()
                    {
                        emit(text)
                    }
                }
            }
            let reason = obj["stop_reason"].as_str().unwrap_or("").to_owned();
            return Ok(Reply {
                message: json!({"role":"assistant","content":content}),
                reason,
                usage,
                http_ms: timer.elapsed().as_millis() as u64,
                retries: retry,
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_usage() {
        let u=Usage::parse(&json!({"input_tokens":4,"output_tokens":8,"cache_read_input_tokens":90,"cache_creation_input_tokens":6})).unwrap();
        assert_eq!((u.input, u.cached, u.output), (100, 90, 8));
        assert!(Usage::parse(&json!({"input_tokens":1})).is_err());
    }
    #[test]
    fn invalid_endpoint() {
        assert!(Client::new("https://test:user@host", "m", "x".into(), 0.8).is_err());
    }
}
