// Actual WPT source files under script/tests/upstream/dom-events. Keep
// explicit counts so a partial run or a skipped script cannot pass.
use super::binary;
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

const CASES: &[(&str, usize)] = &[
    ("AddEventListenerOptions-once.any.js", 4),
    ("AddEventListenerOptions-passive.any.js", 5),
    ("AddEventListenerOptions-signal.any.js", 11),
    ("CustomEvent.html", 3),
    ("Event-cancelBubble.html", 8),
    ("Event-constants.html", 4),
    ("Event-constructors.any.js", 14),
    ("Event-defaultPrevented-after-dispatch.html", 2),
    ("Event-defaultPrevented.html", 8),
    ("Event-dispatch-bubble-canceled.html", 1),
    ("Event-dispatch-handlers-changed.html", 1),
    ("Event-dispatch-multiple-cancelBubble.html", 1),
    ("Event-dispatch-multiple-stopPropagation.html", 1),
    ("Event-dispatch-omitted-capture.html", 1),
    ("Event-dispatch-order-at-target.html", 1),
    ("Event-dispatch-target-moved.html", 1),
    ("Event-dispatch-target-removed.html", 1),
    ("Event-dispatch-order.html", 1),
    ("Event-dispatch-propagation-stopped.html", 1),
    ("Event-dispatch-reenter.html", 1),
    ("Event-dispatch-throwing.html", 2),
    ("Event-initEvent.html", 12),
    ("Event-isTrusted.any.js", 1),
    ("Event-returnValue.html", 7),
    ("Event-stopImmediatePropagation.html", 1),
    ("Event-type-empty.html", 2),
    ("Event-type.html", 3),
    ("EventListener-handleEvent.html", 6),
    ("EventListenerOptions-capture.html", 4),
    ("EventTarget-add-remove-listener.any.js", 1),
    ("EventTarget-addEventListener.any.js", 1),
    ("EventTarget-constructible.any.js", 3),
    ("EventTarget-dispatchEvent-returnvalue.html", 2),
    ("EventTarget-removeEventListener.any.js", 1),
    ("EventTarget-this-of-listener.html", 6),
    ("EventTarget-window-constructor.html", 1),
    ("event-global-replaceable.html", 2),
    ("event-global-set-before-handleEvent-lookup.window.js", 1),
    ("event-src-element-nullable.html", 1),
];

pub(super) const HARNESS: &str = include_str!("../../script/tests/upstream/testharness.js");
pub(super) const REPORT: &str = r#"setup({output:false});
add_completion_callback((tests,h) => {
    document.title = JSON.stringify({status:h.status,count:tests.length,
        failures:tests.filter(t=>t.status!==t.PASS).map(t=>[t.name,t.message])});
});"#;

// JS-only fixtures use the window environment and a running clock. WPT
// constructor tests require a positive timestamp at script evaluation.
fn window_script(source: &str) -> String {
    let mut child = Command::new(binary().with_file_name("chromium-rust-js"))
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let request = serde_json::json!({"nodes":[],"selectors":{},"scripts":[HARNESS,REPORT,source,
        {"phase":"interactive"},{"phase":"DOMContentLoaded"},{"phase":"complete"}],"pumpMs":5});
    writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let output: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    output["title"].as_str().unwrap().to_owned()
}

#[test]
fn upstream_dom_events() {
    run_wpt("dom-events", CASES, &[], 127);
}

pub(super) fn run_wpt(suite: &str, cases: &[(&str, usize)], helpers: &[&str], expected: usize) {
    let dir = format!("script/tests/upstream/{suite}");
    assert_eq!(
        fs::read_dir(&dir).unwrap().count(),
        cases.len() + helpers.len()
    );
    let file = std::env::temp_dir().join(format!(
        "{suite}-{}-{}.html",
        std::process::id(),
        cases[0].0
    ));
    for &(name, count) in cases {
        let source = fs::read_to_string(format!("{dir}/{name}")).unwrap();
        let result = if name.ends_with(".js") {
            window_script(&source)
        } else {
            let mut html = source
                .replace(
                    "src=/resources/testharness.js>",
                    r#"src="/resources/testharness.js">"#,
                )
                .replace(
                    "src=/resources/testharnessreport.js>",
                    r#"src="/resources/testharnessreport.js">"#,
                )
                .replace(
                    r#"<script src="/resources/testharness.js"></script>"#,
                    &format!("<script>{HARNESS}</script>"),
                )
                .replace(
                    r#"<script src="/resources/testharnessreport.js"></script>"#,
                    &format!("<script>{REPORT}</script>"),
                )
                .replace(
                    r#"<script src="../constants.js"></script>"#,
                    &format!(
                        "<script>{}</script>",
                        include_str!("../../script/tests/upstream/dom-constants.js")
                    ),
                );
            for helper in helpers {
                // Keep upstream bytes intact. When inlining an external
                // helper, escape closing tags in its example comments.
                let file = helper.strip_prefix("resources/").unwrap_or(helper);
                let js = fs::read_to_string(format!("{dir}/{file}"))
                    .unwrap()
                    .replace("</script>", r"<\/script>");
                html = html.replace(
                    &format!(r#"<script src="{helper}"></script>"#),
                    &format!("<script>{js}</script>"),
                );
            }
            assert!(!html.contains("<script src="), "{name}");
            fs::write(&file, html).unwrap();
            let out = Command::new(binary())
                .env("PATH", "")
                .env_remove("DISPLAY")
                .args(["--headless", "--virtual-time-budget=10000", "--file"])
                .arg(&file)
                .output()
                .unwrap();
            assert!(out.status.success(), "{name}: {out:?}");
            let text = String::from_utf8(out.stdout).unwrap();
            text.lines().next().unwrap_or_default().to_owned()
        };
        let actual = serde_json::from_str::<serde_json::Value>(&result).ok();
        assert_eq!(
            actual,
            Some(serde_json::json!({"status":0,"count":count,"failures":[]})),
            "{name}: {result}"
        );
    }
    if cases.iter().any(|(name, _)| !name.ends_with(".js")) {
        fs::remove_file(file).unwrap();
    }
    assert_eq!(cases.iter().map(|(_, n)| n).sum::<usize>(), expected);
}
