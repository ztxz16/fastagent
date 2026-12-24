//! Run from the installed Studio directory after installing the browser runtime.
//! No model, credentials, desktop or outbound network required.
use anyhow::{Context, Result, ensure};
use fastagent::client::Browser as _;
use fastagent_studio::browser::{Browser, target};
use serde_json::json;
fn control(s: &str, fragment: &str) -> Result<u32> {
    let row = s
        .lines()
        .find(|l| l.starts_with('[') && l.contains(fragment))
        .context("expected control missing")?;
    Ok(row[1..].split(']').next().unwrap().parse()?)
}
fn main() -> Result<()> {
    let d = tempfile::tempdir()?;
    let url = target("/browser demo")?.unwrap();
    let ro = Browser::new(url.clone(), d.path(), d.path(), false);
    ensure!(
        !ro.schema().to_string().contains("\"download\""),
        "read-only exposes download"
    );
    let b = Browser::new(url, d.path(), d.path(), true);
    let view = |a| b.act(&a).map(|(s, _)| s);
    let page = view(json!({"action":"open"}))?;
    let field = control(&page, "search")?;
    let page = view(json!({"action":"type","ref":field,"text":"Rust"}))?;
    ensure!(
        view(json!({"action":"type","ref":field,"text":"stale"})).is_err(),
        "stale ref accepted"
    );
    let page = view(json!({"action":"click","ref":control(&page,"button")?}))?;
    ensure!(page.contains("F91"), "wrong click result");
    let page = view(json!({"action":"type","ref":control(&page,"search")?,"text":"CDP"}))?;
    let page = view(json!({"action":"press","ref":control(&page,"search")?,"key":"Enter"}))?;
    ensure!(page.contains("F74"), "wrong Enter result: {page}");
    let page = view(json!({"action":"scroll","direction":"down"}))?;
    ensure!(page.contains("深蓝鲸"), "footer not visible");
    let (_,file)=b.act(&json!({"action":"download","ref":control(&page,"sample").or_else(|_|control(&page,"CSV"))?}))?;
    let file = file.context("no attachment")?;
    ensure!(file["name"] == "sample.csv");
    ensure!(
        std::fs::read(d.path().join(file["leaf"].as_str().unwrap()))? == b"name,score\nRust,98\n"
    );
    println!(
        "CDP OK: open, type, stale reference, click, Enter, scroll, CSV bytes, read-only policy"
    );
    drop(b);
    let auto = Browser::automatic(
        "请打开 https://fast-agent.test/ ，输入 Rust 查询。",
        d.path(),
        d.path(),
        false,
    );
    ensure!(auto.available() && !auto.exclusive());
    ensure!(auto.schema()["input_schema"]["properties"]["action"]["enum"] == json!(["open"]));
    let open = json!({"action":"open","url":"https://fast-agent.test/"});
    let page = auto.act(&open)?.0;
    let field = control(&page, "search")?;
    ensure!(!auto.schema().to_string().contains("\"download\""));
    ensure!(auto.act(&json!({"action":"download","ref":field})).is_err());
    ensure!(
        auto.act(&json!({"action":"type","text":"not-user-data","ref":field}))
            .is_err()
    );
    ensure!(!auto.failed());
    auto.act(&json!({"action":"type","text":"Rust","ref":field}))?;
    let page = auto.act(&json!({"action":"scroll","direction":"down"}))?.0;
    let blocked = control(&page, "禁止下载")?;
    for action in ["click", "press"] {
        let error = auto
            .act(&json!({"action":action,"ref":blocked,"key":"Enter"}))
            .unwrap_err();
        ensure!(error.to_string().contains("只读模式禁止下载"));
    }
    ensure!(
        auto.available(),
        "permission denial must not trigger search fallback"
    );
    if std::env::args().any(|s| s == "--idle") {
        println!("waiting for idle expiration");
        std::thread::sleep(std::time::Duration::from_secs(47));
        ensure!(auto.act(&json!({"action":"snapshot"})).is_err());
        ensure!(control(&auto.act(&open)?.0, "search")? != field);
        println!("expired, reopened with fresh refs");
    }
    println!("automatic CDP OK");
    Ok(())
}
