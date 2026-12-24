//! Optional per-deployment metrics. Sampling runs off the model stream.
use crate::model::Deployment;
use fastagent::client::Usage;
use serde_json::{Value, json};
use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const WINDOW: Duration = Duration::from_millis(560);

#[derive(Clone, Copy, Default)]
struct Counters {
    forward: f64,
    requests: u64,
    input: u64,
    cache: u64,
}
impl Counters {
    fn parse(text: &str, name: &str) -> Option<Self> {
        let mut c = Self::default();
        let mut seen = false;
        let model = format!("model_name=\"{name}\"");
        for l in text.lines().filter(|l| {
            l.starts_with("sglang:realtime_tokens_total{")
                || l.starts_with("sglang:per_stage_req_latency_seconds_")
        }) {
            if !l.contains(&model) {
                continue;
            }
            let (labels, v) = l.rsplit_once("} ")?;
            let n = v.trim().parse::<f64>().ok()?;
            if !n.is_finite() || n < 0.0 {
                return None;
            }
            if labels.starts_with("sglang:realtime_tokens_total{") {
                if labels.contains("mode=\"prefill_compute\"") {
                    c.input += n as u64;
                } else if labels.contains("mode=\"prefill_cache\"") {
                    c.cache += n as u64;
                } else {
                    continue;
                }
                seen = true;
            } else if labels.contains("stage=\"prefill_forward\"") {
                // forward spans every chunk. Summing chunked_prefill again double counts.
                if labels.starts_with("sglang:per_stage_req_latency_seconds_sum{") {
                    c.forward += n;
                }
                if labels.starts_with("sglang:per_stage_req_latency_seconds_count{") {
                    c.requests += n as u64;
                }
            }
        }
        seen.then_some(c)
    }
    fn prefill(self, prior: Self, usage: Usage) -> Option<(u64, f64)> {
        let n = self.input.checked_sub(prior.input)?;
        let secs = self.forward - prior.forward;
        // Other requests, resets and delayed counters must not be attributed to this one.
        (self.requests.checked_sub(prior.requests)? == 1
            && n > 0
            && self.cache.checked_sub(prior.cache)? == usage.cached
            && usage.input.checked_sub(usage.cached)? == n
            && secs > 0.0)
            .then_some((n, secs))
    }
}
fn sample(http: &ureq::Agent, deployment: Option<&Deployment>) -> Option<Counters> {
    let deployment = deployment?;
    let url = deployment.metrics_url.as_deref()?;
    let mut response = http.get(url).call().ok()?;
    let text = response
        .body_mut()
        .with_config()
        .limit(4 << 20)
        .read_to_string()
        .ok()?;
    Counters::parse(&text, &deployment.name)
}

enum Signal {
    Begin(Instant),
    First(Instant, Usage),
    Piece(Instant, String),
    Last(Instant, u64),
    Finish,
}
pub struct Meter {
    tx: Sender<Signal>,
    reader: JoinHandle<()>,
}
impl Meter {
    pub fn new(
        emit: fn(Value),
        deployment: Option<Deployment>,
    ) -> (Self, impl Fn(Usage) + Send + Sync + 'static) {
        let (tx, rx) = mpsc::channel();
        let reader = thread::spawn(move || collect(rx, emit, deployment.as_ref()));
        let start = tx.clone();
        (Self { tx, reader }, move |usage| {
            let _ = start.send(Signal::First(Instant::now(), usage));
        })
    }
    pub fn begin(&self) {
        let _ = self.tx.send(Signal::Begin(Instant::now()));
    }
    pub fn counter(&self) -> impl Fn(&str) + Send + Sync + 'static {
        let tx = self.tx.clone();
        move |s| {
            let _ = tx.send(Signal::Piece(Instant::now(), s.to_owned()));
        }
    }
    pub fn end(&self, n: u64) {
        let _ = self.tx.send(Signal::Last(Instant::now(), n));
    }
    pub fn finish(self) {
        let _ = self.tx.send(Signal::Finish);
        let _ = self.reader.join();
    }
}
#[derive(Default, Clone, Copy)]
struct Total {
    n: u64,
    secs: f64,
}
impl Total {
    fn push(&mut self, n: u64, secs: f64) {
        if n > 0 && secs > 0.0 {
            self.n += n;
            self.secs += secs;
        }
    }
    fn rate(&self) -> Option<u64> {
        rate(self.n, self.secs)
    }
}
fn rate(n: u64, secs: f64) -> Option<u64> {
    (secs > 0.0).then(|| (n as f64 / secs).round() as u64)
}

// Only completed API counts enter the durable total. An unfinished stream adds
// a temporary estimate from this request's fragments, never server-wide counters.
struct Decode {
    start: Instant,
    since: Instant,
    tokens: u64,
    buffer: String,
}
impl Decode {
    fn new(start: Instant) -> Self {
        Self {
            start,
            since: start,
            tokens: 0,
            buffer: String::new(),
        }
    }
    fn window(&mut self, at: Instant, count: u64) -> Option<u64> {
        let prior = self.tokens.saturating_sub(1);
        self.tokens += count;
        let secs = at.duration_since(self.since).as_secs_f64();
        self.since = at;
        rate(self.tokens.saturating_sub(1) - prior, secs)
    }
    fn include(&self, mut done: Total, at: Instant, output: u64) -> Total {
        done.push(
            output.saturating_sub(1),
            at.duration_since(self.start).as_secs_f64(),
        );
        done
    }
}
fn effective_prefill(usage: Usage, begin: Instant, first: Instant) -> Option<(u64, f64)> {
    let tokens = usage.input.checked_sub(usage.cached)?;
    let secs = first.checked_duration_since(begin)?.as_secs_f64();
    (tokens > 0 && secs > 0.0).then_some((tokens, secs))
}
fn collect(rx: Receiver<Signal>, emit: fn(Value), deployment: Option<&Deployment>) {
    let http: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .proxy(None)
        .timeout_global(Some(Duration::from_millis(450)))
        .build()
        .into();
    let mut before = sample(&http, deployment);
    // NaiveInfer does not expose SGLang's counters. Keep the two timings separate
    // for the entire turn, including after a transient metrics failure.
    let estimated = before.is_none();
    let mut begin = None;
    let tokenizer = deployment
        .and_then(|d| d.tokenizer.as_ref())
        .and_then(|path| tokenizers::Tokenizer::from_file(path).ok());
    let (mut p, mut d) = (Total::default(), Total::default());
    let mut active: Option<Decode> = None;
    let mut current_p = None;
    let mut calls = 0;
    let mut matched = 0;
    loop {
        let delay = active.as_ref().map_or(Duration::from_secs(3600), |s| {
            WINDOW.saturating_sub(s.since.elapsed())
        });
        let mut live = None;
        let mut running = d;
        match rx.recv_timeout(delay) {
            Ok(Signal::Begin(at)) => {
                begin = Some(at);
                continue;
            }
            Ok(Signal::First(at, usage)) => {
                active = Some(Decode::new(at));
                calls += 1;
                let measured = if estimated {
                    begin.take().and_then(|t| effective_prefill(usage, t, at))
                } else {
                    let now = sample(&http, deployment);
                    let result = now.zip(before).and_then(|(n, b)| n.prefill(b, usage));
                    before = now;
                    result
                };
                current_p = measured.and_then(|(n, s)| rate(n, s));
                if let Some((n, s)) = measured {
                    p.push(n, s);
                    matched += 1;
                }
            }
            frame @ (Ok(Signal::Piece(_, _)) | Err(RecvTimeoutError::Timeout)) => {
                let Some(s) = &mut active else { continue };
                let at = if let Ok(Signal::Piece(at, piece)) = frame {
                    s.buffer.push_str(&piece);
                    if at.duration_since(s.since) < WINDOW {
                        continue;
                    }
                    at
                } else {
                    Instant::now()
                };
                let n = tokenizer
                    .as_ref()
                    .and_then(|t| t.encode_fast(s.buffer.as_str(), false).ok())
                    .map(|e| e.len() as u64);
                s.buffer.clear();
                if let Some(n) = n {
                    live = s.window(at, n);
                    running = s.include(d, at, s.tokens);
                } else {
                    s.since = at;
                }
            }
            Ok(Signal::Last(at, n)) => {
                if let Some(s) = active.take() {
                    d = s.include(d, at, n);
                    running = d;
                }
            }
            Ok(Signal::Finish) | Err(RecvTimeoutError::Disconnected) => break,
        }
        emit(json!({"event":"speed","speed":{
            "live":live,"prefill":if active.is_some(){current_p}else{p.rate()},"decode":running.rate(),
            "calls":calls,"matched":matched,"input":p.n,"output":running.n,"streaming":active.is_some(),
            "prefill_estimated":estimated
        }}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn effective_prefill_counts_new_input_before_decode_only() {
        let t = Instant::now();
        let u = Usage {
            input: 4096,
            cached: 3072,
            output: 0,
        };
        let at = t + Duration::from_millis(250);
        assert_eq!(effective_prefill(u, t, at), Some((1024, 0.25)));
        assert_eq!(effective_prefill(u, t, t), None);
        assert_eq!(effective_prefill(u, at, t), None);
        assert_eq!(effective_prefill(Usage { cached: 4096, ..u }, t, at), None);
    }
    #[test]
    fn isolate_prefill_and_ignore_cached_tokens_and_chunks() {
        let data = r#"sglang:realtime_tokens_total{mode="prefill_compute",model_name="test-model"} 520.0
sglang:realtime_tokens_total{mode="prefill_cache",model_name="test-model"} 3136.0
sglang:per_stage_req_latency_seconds_count{stage="prefill_forward",model_name="test-model"} 1.0
sglang:per_stage_req_latency_seconds_sum{stage="prefill_forward",model_name="test-model"} 0.08
sglang:per_stage_req_latency_seconds_sum{stage="chunked_prefill",model_name="test-model"} 0.04
sglang:realtime_tokens_total{mode="prefill_compute",model_name="other"} 1024"#;
        assert!(Counters::parse(data, "unrelated").is_none());
        let mut c = Counters::parse(data, "test-model").unwrap();
        let usage = Usage {
            input: 3656,
            cached: 3136,
            output: 0,
        };
        assert_eq!(c.prefill(Counters::default(), usage), Some((520, 0.08)));
        assert_eq!(rate(520, 0.08), Some(6500));
        assert!(c.prefill(Counters::default(), Usage::default()).is_none());
        c.requests += 1;
        assert!(c.prefill(Counters::default(), usage).is_none());
        assert!(Counters::default().prefill(c, usage).is_none());
    }
    #[test]
    fn live_and_average_exclude_prefill_and_reconcile_estimates() {
        let start = Instant::now();
        let a = Decode::new(start);
        let done = a.include(Total::default(), start + Duration::from_secs(1), 101);
        assert_eq!(done.rate(), Some(100));
        // The next request spends 60 seconds on tools, waiting and prefill.
        let first = start + Duration::from_secs(61);
        let mut b = Decode::new(first);
        let mid = first + Duration::from_secs(1);
        assert_eq!(b.window(mid, 201), Some(200));
        assert_eq!(b.include(done, mid, b.tokens).rate(), Some(150));
        let end = first + Duration::from_secs(2);
        assert_eq!(b.window(end, 300), Some(300));
        assert_eq!(b.include(done, end, b.tokens).rate(), Some(200));
        let final_total = b.include(done, end, 471);
        assert_eq!(final_total.rate(), Some(190));
        assert_eq!(final_total.n, 570);
        assert_eq!(b.include(done, end, 1).rate(), Some(100));
    }
    #[test]
    fn use_weighted_decode_average_and_handle_empty_windows() {
        let mut d = Total::default();
        assert_eq!(d.rate(), None);
        d.push(300, 1.0);
        d.push(200, 0.25);
        assert_eq!(d.rate(), Some(400));
    }
}
