//! Captured from a standalone module with one tested and one untested package.
//! The module uses only the standard library. These are not benchmark cases.
use fastagent::memory::{Memory, Observation};

fn sample(case: &str) -> &'static str {
    let log = include_str!("fixtures/go-packages.txt");
    log.split_once(&format!("=={case}==\n"))
        .unwrap()
        .1
        .split_once("==")
        .unwrap()
        .0
}
fn check(command: &str, text: &str, code: i32) -> String {
    let mut m = Memory::default();
    let (result, _) = m.observe(Observation {
        step: 1,
        name: "Bash",
        label: "go",
        target: command,
        text,
        failed: code != 0,
        code: Some(code),
        elapsed_ms: 1,
        before: Some("base".into()),
        after: Some("base".into()),
        executed: true,
    });
    assert_eq!(m.has_check(), result == "passed");
    result
}
#[test]
fn mixed_packages_can_run_real_tests() {
    let v = sample("mixed");
    assert_eq!(check("go test -count=1 ./...", v, 0), "passed");
    assert_eq!(
        check("go test ./...", &format!("{}{}", sample("selected"), v), 0),
        "passed"
    );
    assert_eq!(
        check("go test ./...", "ok  \tapp/pkg\t(cached)\n", 0),
        "passed"
    );
}
#[test]
fn failing_package_overrides_empty_siblings_and_masked_exit() {
    let v = sample("failed");
    assert_eq!(check("go test ./...", v, 1), "failed");
    assert_eq!(check("go test ./... | tail", v, 0), "failed");
    assert_eq!(
        check("go test ./...", &format!("{}{}", sample("mixed"), v), 1),
        "failed"
    );
}
#[test]
fn an_empty_selection_is_not_a_pass() {
    assert_eq!(
        check("go test -run Missing ./...", sample("selected"), 0),
        "empty"
    );
    assert_eq!(check("go test ./lib", sample("empty"), 0), "empty");
}
#[test]
fn incomplete_and_ambiguous_evidence_is_not_a_pass() {
    let v = sample("mixed");
    for cmd in [
        "go test ./... | tail",
        "go test -list . ./...",
        "go test ./... || true",
    ] {
        assert_eq!(check(cmd, v, 0), "unconfirmed");
    }
    assert_eq!(
        check(
            "go test ./...",
            &format!("{}… [63 bytes omitted] …", sample("empty")),
            0
        ),
        "unconfirmed"
    );
    assert_eq!(check("go test ./...", "ok  looks good", 0), "unconfirmed");
}
