//! Workspace-wide Messages endpoint. Never serialize the saved credential into
//! a snapshot, an event, a turn input or a conversation.
use anyhow::{Context, Result, ensure};
use fastagent::{client::validate_base, store};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, io::ErrorKind, path::Path, time::Duration};

/// Operator-provided hints for one endpoint and model. The UI never writes these.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Deployment {
    base: String,
    pub name: String,
    pub metrics_url: Option<String>,
    pub tokenizer: Option<std::path::PathBuf>,
    #[serde(default)]
    pub d37_compat: bool,
}

impl Deployment {
    fn matches(&self, base: &str, name: &str) -> bool {
        fn root(s: &str) -> &str {
            s.strip_suffix("/v1").unwrap_or(s)
        }
        self.name == name && root(&self.base) == root(base)
    }
}

#[derive(Serialize, Deserialize)]
pub struct Model {
    pub base: String,
    pub name: String,
    pub revision: String,
    key: String,
    #[serde(skip)]
    deployment: Option<Deployment>,
}

fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 256
        && !s.starts_with('-')
        && s.chars()
            .all(|c| c.is_alphanumeric() || "._-/:@+".contains(c))
}

impl Model {
    pub fn load() -> Result<Self> {
        let mut m = Self {
            base: String::new(),
            name: String::new(),
            revision: "default".into(),
            key: String::new(),
            deployment: None,
        };
        if let Ok(base) = std::env::var("FASTAGENT_HUB_ENDPOINT") {
            ensure!(
                base.starts_with("http://127.0.0.1:"),
                "Hub requires a loopback endpoint"
            );
            m.base = base;
            m.name = std::env::var("FASTAGENT_HUB_MODEL")?;
            m.revision = std::env::var("FASTAGENT_HUB_INSTANCE")?;
            m.validate()?;
            return Ok(m);
        }
        match fs::read("settings/defaults.json") {
            Ok(bytes) => {
                let mut d: Deployment = serde_json::from_slice(&bytes)
                    .context("检查 settings/defaults.json 的字段及格式")?;
                d.base = d.base.trim_end_matches('/').to_owned();
                m.base.clone_from(&d.base);
                m.name.clone_from(&d.name);
                m.validate()?;
                if let Some(url) = &d.metrics_url {
                    ensure!(
                        validate_base(url).is_ok()
                            && !url.contains('\\')
                            && url
                                .parse::<ureq::http::Uri>()
                                .is_ok_and(|uri| uri.host().is_some()),
                        "metrics_url 需要不含凭据的 HTTP(S) 地址"
                    );
                }
                ensure!(
                    d.tokenizer.as_ref().is_none_or(|path| path.is_absolute()),
                    "tokenizer 需要绝对路径"
                );
                m.deployment = Some(d);
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        match fs::read("settings/model.json") {
            Ok(bytes) => {
                let mut saved: Self = serde_json::from_slice(&bytes).context("读取模型设置失败")?;
                saved.validate()?;
                saved.deployment = m.deployment;
                return Ok(saved);
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        Ok(m)
    }
    pub(crate) fn profile(&self) -> Option<&Deployment> {
        self.deployment
            .as_ref()
            .filter(|d| d.matches(&self.base, &self.name))
    }
    pub fn public(&self) -> Value {
        if std::env::var_os("FASTAGENT_HUB_ENDPOINT").is_some() {
            return json!({"managed":true, "name":self.name, "revision":self.revision});
        }
        let defaults = self.deployment.as_ref();
        json!({"base":self.base,"name":self.name,"has_key":!self.key.is_empty(),
            "revision":self.revision,"default_base":defaults.map(|d| &d.base),
            "default_model":defaults.map(|d| &d.name)})
    }
    fn validate(&self) -> Result<()> {
        let u = self.base.parse::<ureq::http::Uri>().ok();
        let host = u.as_ref().and_then(|u| u.host()).unwrap_or("");
        ensure!(
            self.base.len() <= 2048
                && !host.is_empty()
                && !self.base.contains('\\')
                && validate_base(&self.base).is_ok()
                && !self.base.ends_with("/messages")
                && !self.base.ends_with("/models"),
            "请填写 HTTP(S) 服务根地址，可带 /v1，不要包含密钥或具体接口路径"
        );
        ensure!(valid_name(&self.name), "请输入有效的模型 ID，不能含空格");
        ensure!(
            self.key.len() <= 4096 && self.key.bytes().all(|v| v.is_ascii_graphic()),
            "API Key 格式无效"
        );
        ensure!(
            self.key.is_empty()
                || self.base.starts_with("https://")
                || (matches!(host, "127.0.0.1" | "localhost")
                    && u.as_ref().and_then(|v| v.port_u16()).is_some()),
            "带 API Key 时请使用 HTTPS 或带端口的本机回环地址"
        );
        Ok(())
    }
    pub fn proposed(&self, p: &Value) -> Result<Self> {
        ensure!(
            std::env::var_os("FASTAGENT_HUB_ENDPOINT").is_none(),
            "请在 FastLLM Hub 中选择模型"
        );
        ensure!(
            p["revision"] == self.revision,
            "模型配置已变化，请重新打开设置"
        );
        let base = p["base"]
            .as_str()
            .unwrap_or("")
            .trim()
            .trim_end_matches('/')
            .to_owned();
        let name = p["name"].as_str().unwrap_or("").trim().to_owned();
        let key = match p.get("key") {
            Some(v) => v.as_str().context("API Key 格式无效")?.trim().to_owned(),
            None if base == self.base => self.key.clone(),
            None => String::new(),
        };
        let next = Self {
            base,
            name,
            key,
            deployment: self.deployment.clone(),
            revision: self.revision.clone(),
        };
        next.validate()?;
        Ok(next)
    }
    pub fn save(&self) -> Result<()> {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create("settings")?;
        store::atomic(
            Path::new("settings"),
            "model.json",
            &serde_json::to_vec(self)?,
        )
    }
    pub fn authorize(&self, worker: &mut std::process::Command) {
        if !self.key.is_empty() {
            worker.env("FASTAGENT_API_KEY", &self.key);
        }
    }
    pub fn list(&self) -> Result<Value> {
        let http: ureq::Agent = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(6)))
            .build()
            .into();
        let base = self.base.strip_suffix("/v1").unwrap_or(&self.base);
        let mut req = http.get(format!("{base}/v1/models"));
        if !self.key.is_empty() {
            req = req.header("x-api-key", &self.key);
        }
        let mut resp = req
            .call()
            .ok()
            .context("无法连接模型服务，请检查开发机到该地址的网络")?;
        ensure!(
            resp.status().is_success(),
            "获取列表失败（HTTP {}），可手填模型 ID",
            resp.status().as_u16()
        );
        let bytes = resp
            .body_mut()
            .with_config()
            .limit(1024 * 1024)
            .read_to_vec()
            .ok()
            .context("模型列表不可读")?;
        let v: Value = serde_json::from_slice(&bytes)
            .ok()
            .context("服务未返回 JSON 模型列表，可手填模型 ID")?;
        let mut ids = v["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["id"].as_str())
            .filter(|s| valid_name(s) && *s != self.key)
            .take(500)
            .collect::<Vec<_>>();
        ids.sort_unstable();
        ids.dedup();
        ensure!(!ids.is_empty(), "没有可用的模型列表，可手填模型 ID");
        Ok(json!(ids))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_configured_endpoint_and_model_share_a_profile() {
        let mut cfg = json!({"base":"http://localhost:8000", "name":"test-model"});
        let d: Deployment = serde_json::from_value(cfg.clone()).unwrap();
        assert!(!d.d37_compat && d.metrics_url.is_none() && d.tokenizer.is_none());
        assert!(d.matches("http://localhost:8000/v1", "test-model"));
        assert!(!d.matches("http://localhost:8000", "other"));
        assert!(!d.matches("http://localhost:8001", "test-model"));
        cfg["key"] = json!("not-allowed");
        assert!(serde_json::from_value::<Deployment>(cfg).is_err());
    }
}
