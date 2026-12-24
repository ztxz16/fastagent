//! Opt-in query broker. No arbitrary URL fetches, project credentials or redirects.
use anyhow::{Result, bail, ensure};
use regex::{Captures, Regex};
use std::{sync::LazyLock, time::Duration};
use url::Url;

/// The configured mode belongs to one conversation. A turn may override it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Off,
    #[default]
    Auto,
    Force,
}
impl Mode {
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Auto => "auto",
            Self::Force => "force",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "不联网",
            Self::Auto => "自动联网",
            Self::Force => "每轮搜索",
        }
    }
    pub fn parse(value: &serde_json::Value) -> Result<Self> {
        serde_json::from_value(value.clone())
            .map_err(|_| anyhow::anyhow!("联网模式请选择 off、auto 或 force"))
    }
    pub fn for_turn(self, params: &serde_json::Value) -> Result<Self> {
        match params.get("web_search") {
            None => Ok(self),
            Some(serde_json::Value::Bool(true)) => Ok(Self::Force),
            Some(serde_json::Value::Bool(false)) => Ok(Self::Off),
            Some(value) => Self::parse(value),
        }
    }
}

// A worker is a short-lived process. Share only an expiry time across workers
// and terminal invocations, outside the agent's workspace. No queries on disk here.
const PAUSE: u64 = 120;
const MARKER: &str = "web-retry-after";
fn clock() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn delay_at(folder: &std::path::Path, now: u64) -> u64 {
    std::fs::read_to_string(folder.join(MARKER))
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|until| until.saturating_sub(now))
        .filter(|&s| s <= PAUSE)
        .unwrap_or(0)
}
pub fn delay() -> u64 {
    delay_at(std::path::Path::new("runs"), clock())
}

#[derive(Debug)]
pub struct Offline;
impl std::fmt::Display for Offline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("联网搜索暂不可用，已切换至离线处理。请根据现有信息继续，说明无法核实的内容。")
    }
}
impl std::error::Error for Offline {}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Source {
    Yahoo,
    Bing,
}
impl Source {
    fn endpoint(self, q: &str) -> Url {
        let (base, key) = match self {
            Self::Yahoo => ("https://search.yahoo.co.jp/search", "p"),
            Self::Bing => (
                "https://www.bing.com/search?format=rss&setlang=en&cc=us",
                "q",
            ),
        };
        let mut url = Url::parse(base).unwrap();
        url.query_pairs_mut().append_pair(key, q);
        url
    }
    fn name(self) -> &'static str {
        match self {
            Self::Yahoo => "Yahoo! JAPAN",
            Self::Bing => "Bing",
        }
    }
}
#[derive(Debug)]
struct Hit {
    title: String,
    url: String,
    summary: String,
}

pub(crate) fn validate(raw: &str) -> Result<&str> {
    let q = raw.trim();
    ensure!(
        (2..=180).contains(&q.chars().count()) && !q.chars().any(char::is_control),
        "请使用 2 到 180 个字符的单行公开关键词"
    );
    static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)(?:[a-z]:[\\/]|(?:^|\s)(?:/|\.\.?/|~/)|[\\{}]|://|@|localhost|(?:\d{1,3}\.){3}\d{1,3}|(?:password|secret|api[_-]?key|token)\s*[:=]|bearer\s|-----BEGIN|(?:sk-|gh[pousr]_|github_pat_|xox[baprs]-|AKIA)[a-z0-9_-]{6,}|[a-zA-Z0-9_-]{40,})"
    ).unwrap()
    });
    ensure!(
        !PRIVATE.is_match(q),
        "关键词疑似包含私有路径、凭据或地址，请改用简短的公开关键词"
    );
    Ok(q)
}

fn decode(s: &str) -> String {
    static ENTITY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"&(#x[0-9a-fA-F]{1,8}|#[0-9]{1,8}|amp|apos|quot|lt|gt|nbsp);").unwrap()
    });
    ENTITY
        .replace_all(s, |m: &Captures<'_>| {
            let ch = match &m[1] {
                "amp" => Some('&'),
                "apos" => Some('\''),
                "quot" => Some('"'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "nbsp" => Some(' '),
                n if n.starts_with("#x") => u32::from_str_radix(&n[2..], 16)
                    .ok()
                    .and_then(char::from_u32),
                n => n[1..].parse::<u32>().ok().and_then(char::from_u32),
            };
            ch.unwrap_or(' ').to_string()
        })
        .into_owned()
}
fn plain(s: &str, n: usize) -> String {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").unwrap());
    decode(&TAG.replace_all(s, ""))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(n)
        .collect()
}
fn link(s: &str) -> Option<Url> {
    let mut u = Url::parse(&decode(s)).ok()?;
    let d = u.domain()?.trim_end_matches('.');
    if !matches!(u.scheme(), "https" | "http")
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
        || !d.contains('.')
        || u.as_str().len() > 480
        || [
            ".localhost",
            ".local",
            ".internal",
            ".lan",
            ".invalid",
            ".test",
        ]
        .iter()
        .any(|x| d.ends_with(x))
    {
        return None;
    }
    u.set_fragment(None);
    Some(u)
}

fn parse(source: Source, body: &str, query: &str) -> Vec<Hit> {
    // Parse only plain titles, links and snippets in organic entries. Markup
    // changes or a challenge page yield no entries; never execute page code.
    static HTML: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is)<li>\s*<a href="([^"]+)"[^>]*>(.*?)</a>\s*<div[^>]*>(.*?)</div>"#)
            .unwrap()
    });
    static RSS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)<item>\s*<title>(.*?)</title>\s*<link>(.*?)</link>.*?<description>(.*?)</description>").unwrap()
    });
    let (pattern, title, href) = match source {
        Source::Yahoo => (&*HTML, 2, 1),
        Source::Bing => (&*RSS, 1, 2),
    };
    let site = query
        .split_whitespace()
        .find_map(|s| s.strip_prefix("site:"))
        .map(|s| s.trim_end_matches('/').to_lowercase());
    let mut hits: Vec<Hit> = Vec::new();
    for m in pattern.captures_iter(body).take(24) {
        let Some(u) = link(&m[href]) else { continue };
        let host = u.domain().unwrap();
        if site
            .as_ref()
            .is_some_and(|s| host != s && !host.ends_with(&format!(".{s}")))
        {
            continue;
        }
        let title = plain(&m[title], 110);
        if title.is_empty() || hits.iter().any(|h| h.url == u.as_str()) {
            continue;
        }
        let summary = plain(&m[3], 220);
        hits.push(Hit {
            title,
            url: u.to_string(),
            summary,
        });
    }
    // Prefer literal matches and avoid irrelevant fallback results.
    let words: Vec<_> = query
        .split_whitespace()
        .filter(|w| !w.starts_with("site:"))
        .map(|s| s.trim_matches('"').to_lowercase())
        .filter(|s| s.len() >= 2)
        .collect();
    let score = |h: &Hit| {
        let all = format!("{} {} {}", h.title, h.url, h.summary).to_lowercase();
        words.iter().filter(|s| all.contains(s.as_str())).count()
    };
    if !words.is_empty() && words.iter().all(|w| w.is_ascii()) {
        hits.retain(|h| score(h) > 0);
    }
    // Prefer original documentation over a translated mirror for an
    // English or Chinese query. Preserve the provider's ordering on ties.
    let kana = |s: &str| s.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}'));
    let ja = kana(query);
    hits.sort_by_key(|h| {
        let same_language = ja == kana(&h.title);
        let host = Url::parse(&h.url)
            .ok()
            .and_then(|u| u.domain().map(str::to_owned))
            .unwrap_or_default();
        let relevant_domain = words
            .iter()
            .any(|w| w.len() >= 3 && host.split('.').any(|p| p == w));
        std::cmp::Reverse((score(h), same_language, relevant_domain))
    });
    hits.truncate(5);
    hits
}
fn fetch(source: Source, q: &str) -> Result<Vec<Hit>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .into();
    let mut r = agent
        .get(source.endpoint(q).as_str())
        .header(
            "User-Agent",
            concat!("FastAgent/", env!("CARGO_PKG_VERSION"), " (local search)"),
        )
        .header("Accept-Encoding", "identity")
        .call()?;
    ensure!(r.status().as_u16() == 200, "search unavailable");
    let body = r.body_mut().with_config().limit(512 * 1024).read_to_vec()?;
    Ok(parse(source, std::str::from_utf8(&body)?, q))
}
pub fn lookup(raw: &str) -> Result<String> {
    Ok(results(raw)?.text)
}

/// Keep destinations separate from untrusted titles and snippets.
#[derive(Debug)]
pub(crate) struct Results {
    pub text: String,
    pub links: Vec<String>,
}
pub(crate) fn results(raw: &str) -> Result<Results> {
    lookup_with(raw, std::path::Path::new("runs"), clock, fetch)
}

fn lookup_with(
    raw: &str,
    dir: &std::path::Path,
    now: impl Fn() -> u64,
    mut request: impl FnMut(Source, &str) -> Result<Vec<Hit>>,
) -> Result<Results> {
    let q = validate(raw)?;
    if delay_at(dir, now()) > 0 {
        return Err(Offline.into());
    }
    let mut reachable = false;
    for source in [Source::Yahoo, Source::Bing] {
        let Ok(hits) = request(source, q) else {
            continue;
        };
        reachable = true;
        if hits.is_empty() {
            continue;
        }
        let mut result = format!("{} · 网络搜索摘要（未经核实）\n", source.name());
        for (i, h) in hits.iter().enumerate() {
            result.push_str(&format!(
                "\n{}. {}\n{}\n{}\n",
                i + 1,
                h.title,
                h.url,
                h.summary
            ));
        }
        return Ok(Results {
            text: result,
            links: hits.into_iter().map(|h| h.url).collect(),
        });
    }
    if !reachable {
        // A failure of both providers opens the circuit. Empty result sets don't.
        if std::fs::create_dir_all(dir).is_ok() {
            let _ = fastagent::store::atomic(
                dir,
                MARKER,
                now().saturating_add(PAUSE).to_string().as_bytes(),
            );
        }
        return Err(Offline.into());
    }
    bail!("没有可用的公开搜索结果。请尝试更简短的关键词，或说明无法核实的内容。")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modes_and_overrides() {
        use serde_json::json;
        assert_eq!(Mode::default(), Mode::Auto);
        assert_eq!(Mode::Off.for_turn(&json!({})).unwrap(), Mode::Off);
        assert_eq!(
            Mode::Auto.for_turn(&json!({"web_search":true})).unwrap(),
            Mode::Force
        );
        assert_eq!(
            Mode::Force.for_turn(&json!({"web_search":false})).unwrap(),
            Mode::Off
        );
        assert!(Mode::parse(&json!("automatic")).is_err());
        for m in [Mode::Off, Mode::Auto, Mode::Force] {
            assert_eq!(Mode::parse(&json!(m.key())).unwrap(), m);
        }
    }
    fn example() -> Vec<Hit> {
        vec![Hit {
            title: "sample".into(),
            url: "https://example.org/".into(),
            summary: "sample".into(),
        }]
    }
    #[test]
    fn outage_blocks_cross_turn_retries_and_recovers() {
        let d = tempfile::tempdir().unwrap();
        let mut calls = vec![];
        let err = lookup_with(
            "rust docs",
            d.path(),
            || 100,
            |s, _| {
                calls.push(s);
                bail!("unreachable")
            },
        )
        .unwrap_err();
        assert!(err.is::<Offline>());
        assert_eq!(calls, [Source::Yahoo, Source::Bing]);
        assert_eq!(delay_at(d.path(), 101), 119);
        assert!(
            lookup_with(
                "another",
                d.path(),
                || 219,
                |_, _| panic!("no network during pause")
            )
            .unwrap_err()
            .is::<Offline>()
        );
        assert!(
            lookup_with(
                "again",
                d.path(),
                || 220,
                |s, _| {
                    assert_eq!(s, Source::Yahoo);
                    Ok(example())
                }
            )
            .is_ok()
        );
        assert_eq!(delay_at(d.path(), 221), 0);
    }
    #[test]
    fn empty_results_bad_input_and_failover_do_not_trip() {
        let d = tempfile::tempdir().unwrap();
        let res = lookup_with(
            "rust docs",
            d.path(),
            || 100,
            |s, _| {
                if s == Source::Yahoo {
                    bail!("timeout")
                } else {
                    Ok(example())
                }
            },
        )
        .unwrap();
        assert!(res.text.contains("Bing"));
        assert_eq!(res.links, ["https://example.org/"]);
        let err = lookup_with("no matching doc", d.path(), || 101, |_, _| Ok(vec![])).unwrap_err();
        assert!(!err.is::<Offline>());
        assert!(
            lookup_with(
                "/private/path",
                d.path(),
                || 102,
                |_, _| panic!("must not send")
            )
            .is_err()
        );
        assert_eq!(delay_at(d.path(), 103), 0);
    }
    #[test]
    fn private_queries_never_leave() {
        for s in [
            "a\nb",
            "password=123",
            "C:\\Users\\joe",
            "/home/bob/tmp",
            "sk-example-test",
            "10.0.0.2",
            "user@example.org",
            "./config",
            "Bearer zzz",
        ] {
            assert!(validate(s).is_err(), "{s}");
        }
        let q = "rust & C++ site:doc.rust-lang.org";
        assert_eq!(validate(q).unwrap(), q);
        assert_eq!(Source::Yahoo.endpoint(q).query_pairs().next().unwrap().1, q);
    }
    #[test]
    fn html_is_data_and_links_are_checked() {
        let html = r#"<li><a href="https://docs.example.org/a?x=1&amp;y=2" rel="noreferrer">Text &amp; <b>Code</b></a><div>hello&nbsp;&#20320;&#x597D;</div></li>"#;
        let hits = parse(Source::Yahoo, &html.repeat(2), "code site:example.org");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Text & Code");
        assert_eq!(hits[0].summary, "hello 你好");
        assert_eq!(hits[0].url, "https://docs.example.org/a?x=1&y=2");
        for u in [
            "javascript:alert(0)",
            "http://127.0.0.1",
            "http://[::1]",
            "https://me:pass@a.com/",
            "https://host.local",
            "https://localhost",
            "file:///tmp",
        ] {
            assert!(link(u).is_none(), "{u}");
        }
        assert!(parse(Source::Yahoo, html, "code site:badexample.org").is_empty());
        assert!(parse(Source::Yahoo, "<h1>Challenge</h1>", "foo").is_empty());
    }
    #[test]
    fn rss_and_relevance() {
        let rss = "<item><title>Foo</title><link>https://example.org</link><description>bar</description></item>";
        assert_eq!(parse(Source::Bing, rss, "Foo").len(), 1);
        assert!(parse(Source::Bing, rss, "unrelated").is_empty());
    }
}
