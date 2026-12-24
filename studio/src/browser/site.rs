//! Deliver only public, same-origin HTTPS resources to the networkless renderer.
//! No credentials, browser headers or ambient proxy settings cross the boundary.
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};
use ureq::unversioned::{
    resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
    transport::{DefaultConnector, NextTimeout},
};
use url::Url;

const DEMO: &str = "https://fast-agent.test/";
const LIMIT: u64 = 5 * 1024 * 1024;

pub(super) fn parse(value: &str) -> Result<Url> {
    if value == "demo" {
        return Ok(Url::parse(DEMO)?);
    }
    let u = Url::parse(value).context("请使用完整的公开 HTTPS 地址，或输入 demo")?;
    let host = u.domain().unwrap_or_default().trim_end_matches('.');
    ensure!(
        u.scheme() == "https"
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && host.contains('.')
            && !host.ends_with(".local")
            && !host.ends_with(".internal")
            && !host.ends_with(".localhost")
            && !host.ends_with(".lan")
            && host != "localhost"
            && value.len() <= 2048
            && !value.chars().any(|c| c.is_control() || c.is_whitespace()),
        "仅支持 HTTPS 公网域名、标准端口和无登录凭据的地址"
    );
    Ok(u)
}

fn public(ip: Ipv4Addr) -> bool {
    let [a, b, _, _] = ip.octets();
    !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_documentation()
        && !matches!(a, 0 | 224..=255)
        && !(a == 100 && (64..=127).contains(&b))
        && !(a == 198 && (18..=19).contains(&b))
        && !(a == 192 && (b == 0 || b == 88))
        && ip != Ipv4Addr::new(168, 63, 129, 16)
}
#[derive(Debug)]
struct PublicOnly;
impl Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        cfg: &ureq::config::Config,
        t: NextTimeout,
    ) -> std::result::Result<ResolvedSocketAddrs, ureq::Error> {
        let all = DefaultResolver::default().resolve(uri, cfg, t)?;
        let mut ok = self.empty();
        for addr in all.iter() {
            if let IpAddr::V4(v) = addr.ip()
                && public(v)
                && addr.port() == 443
            {
                ok.push(*addr);
            }
        }
        if ok.is_empty() {
            Err(ureq::Error::HostNotFound)
        } else {
            Ok(ok)
        }
    }
}
pub(super) struct Site {
    pub url: Url,
    client: ureq::Agent,
}
impl Site {
    pub fn new(url: Url) -> Self {
        let cfg = ureq::Agent::config_builder()
            .proxy(None)
            .https_only(true)
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(7)))
            .build();
        Self {
            url,
            client: ureq::Agent::with_parts(cfg, DefaultConnector::new(), PublicOnly),
        }
    }
    pub fn resource(&self, p: &Value) -> Result<Value> {
        let req = &p["request"];
        let url = parse(req["url"].as_str().unwrap_or_default())?;
        ensure!(
            url.origin() == self.url.origin() && req["method"] == "GET",
            "已拦截不同来源或非 GET 请求"
        );
        ensure!(
            !matches!(
                p["resourceType"].as_str(),
                Some("Media" | "Font" | "Image" | "WebSocket" | "EventSource")
            ),
            "已略过非文本资源"
        );
        let mut headers = vec![];
        let status;
        let data;
        if self.url.host_str() == Some("fast-agent.test") {
            let (mime, payload) = match url.path() {
                "/" => ("text/html; charset=utf-8", include_str!("demo.html")),
                "/sample.csv" => ("text/csv; charset=utf-8", "name,score\nRust,98\n"),
                _ => anyhow::bail!("示例资源不存在"),
            };
            headers.push(json!({"name":"Content-Type","value":mime}));
            status = 200;
            data = payload.as_bytes().to_vec();
        } else {
            let mut response = self
                .client
                .get(url.as_str())
                .header("Accept-Encoding", "identity")
                .header("User-Agent", "FastAgent/0.5 (isolated browser)")
                .call()
                .context("页面请求失败")?;
            status = response.status().as_u16();
            for k in [
                "content-type",
                "content-disposition",
                "content-encoding",
                "content-security-policy",
                "x-content-type-options",
                "referrer-policy",
                "location",
            ] {
                for h in response.headers().get_all(k) {
                    if let Ok(v) = h.to_str() {
                        if k == "location" {
                            ensure!(url.join(v)?.origin() == self.url.origin(), "跨站重定向");
                        }
                        headers.push(json!({"name":k,"value":v}));
                    }
                }
            }
            data = response
                .body_mut()
                .with_config()
                .limit(LIMIT)
                .read_to_vec()
                .context("资源过大或未完整读取")?;
        }
        Ok(
            json!({"requestId":p["requestId"],"responseCode":status,"responseHeaders":headers,"body":STANDARD.encode(data)}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn address_policy() {
        for s in [
            "file:///a",
            "https://localhost",
            "http://example.org",
            "https://127.1",
            "https://[::1]/",
            "https://u:p@example.org",
            "https://www.example.org:8000",
            "https://a.internal",
        ] {
            assert!(parse(s).is_err(), "{s}")
        }
        for s in [
            "10.0.0.15",
            "127.0.0.1",
            "169.254.169.254",
            "192.168.0.1",
            "172.16.0.1",
            "100.100.100.200",
            "0.0.0.0",
            "224.1.2.3",
        ] {
            assert!(!public(s.parse().unwrap()));
        }
        assert!(public("93.184.216.34".parse().unwrap()));
    }
    #[test]
    fn only_explicit_origin() {
        let s = Site::new(parse("demo").unwrap());
        for (url, m) in [
            ("https://other.test/", "GET"),
            (DEMO, "POST"),
            ("file:///file", "GET"),
        ] {
            assert!(
                s.resource(&json!({"request":{"url":url,"method":m}}))
                    .is_err()
            );
        }
        assert_eq!(
            s.resource(&json!({"request":{"url":DEMO,"method":"GET"}}))
                .unwrap()["responseCode"],
            200
        );
    }
}
