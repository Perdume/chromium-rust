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
pub(super) fn window_script(source: &str) -> String {
    let request = serde_json::json!({"nodes":[],"selectors":{},"scripts":[HARNESS,REPORT,source,
        {"phase":"interactive"},{"phase":"DOMContentLoaded"},{"phase":"complete"}],"pumpMs":5});
    run_window(request)
}

pub(super) fn run_window(request: serde_json::Value) -> String {
    let mut child = Command::new(binary().with_file_name("chromium-rust-js"))
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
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
            if source
                .lines()
                .any(|line| line == "// META: script=../../resources/testhelper.js")
            {
                assert!(helpers.contains(&"../../resources/testhelper.js"));
                let helper = fs::read_to_string(format!("{dir}/testhelper.js")).unwrap();
                // Keep the helper in its own script so a strict-mode prologue
                // in the original WPT continues to apply.
                run_window(
                    serde_json::json!({"nodes":[],"selectors":{},"scripts":[HARNESS,REPORT,helper,source,
                    {"phase":"interactive"},{"phase":"DOMContentLoaded"},{"phase":"complete"}],"pumpMs":5}),
                )
            } else {
                window_script(&source)
            }
        } else {
            let mut html = source
                .replace(
                    r#"src="/resources/testharness.js" type="text/javascript">"#,
                    r#"src="/resources/testharness.js">"#,
                )
                .replace(
                    r#"src="/resources/testharnessreport.js" type="text/javascript">"#,
                    r#"src="/resources/testharnessreport.js">"#,
                )
                .replace(
                    "<script src = '/resources/testharness",
                    "<script src='/resources/testharness",
                )
                .replace(
                    r#"src="/web-animations/resources/timing-override.js">"#,
                    r#"src="../../resources/timing-override.js">"#,
                )
                .replace(
                    r#"src="/web-animations/testcommon.js">"#,
                    r#"src="../../testcommon.js">"#,
                )
                .replace("src='../html/resources/common.js'>", r#"src="common.js">"#)
                .replace(r#"src="/html/resources/common.js">"#, r#"src="common.js">"#)
                .replace(
                    "src='/resources/testharness.js'>",
                    r#"src="/resources/testharness.js">"#,
                )
                .replace(
                    "src='/resources/testharnessreport.js'>",
                    r#"src="/resources/testharnessreport.js">"#,
                )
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
            // Use the same pinned WPT font in the local-file runner.
            if suite == "cssom-geometry" && html.contains("/fonts/ahem.css") {
                use base64::prelude::{BASE64_STANDARD, Engine as _};
                let font = BASE64_STANDARD
                    .encode(include_bytes!("../../script/tests/upstream/fonts/Ahem.ttf"));
                let css = format!(
                    r#"<style>@font-face{{font-family:Ahem;src:url(data:font/ttf;base64,{font}) format("truetype")}}</style>"#
                );
                for end in [">", " />"] {
                    html = html.replace(
                        &format!(
                            r#"<link rel="stylesheet" type="text/css" href="/fonts/ahem.css"{end}"#
                        ),
                        &css,
                    );
                }
                assert!(!html.contains("/fonts/ahem.css"));
            }
            // Typed OM tests in several WPT directories share one helper.
            if suite.starts_with("css-typed-") && helpers.is_empty() {
                let helper =
                    include_str!("../../script/tests/upstream/css-typed-units/testhelper.js")
                        .replace("</script>", r"<\/script>");
                for path in [
                    "../resources/testhelper.js",
                    "../../resources/testhelper.js",
                    "/css/css-typed-om/resources/testhelper.js",
                ] {
                    html = html.replace(
                        &format!(r#"<script src="{path}"></script>"#),
                        &format!("<script>{helper}</script>"),
                    );
                }
            }
            for helper in helpers {
                // Keep upstream bytes intact. When inlining an external
                // helper, escape closing tags in its example comments.
                let local = helper.strip_prefix("../../").unwrap_or(helper);
                let file = local.strip_prefix("resources/").unwrap_or(local);
                let js = fs::read_to_string(format!("{dir}/{file}"))
                    .unwrap()
                    .replace("</script>", r"<\/script>");
                html = html.replace(
                    &format!("<script src={helper}></script>"),
                    &format!("<script>{js}</script>"),
                );
                html = html.replace(
                    &format!("<script src='{helper}'></script>"),
                    &format!("<script>{js}</script>"),
                );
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

pub(super) fn check_baseline(source: &str, count: usize, expected: &str) {
    let result: serde_json::Value = serde_json::from_str(&window_script(source)).unwrap();
    check_result_baseline(&result, count, expected);
}
pub(super) fn check_result_baseline(result: &serde_json::Value, count: usize, expected: &str) {
    use std::fmt::Write as _;
    assert_eq!(result["status"], 0);
    assert_eq!(result["count"], count);
    let mut observed = String::from("This is a testharness.js-based test.\n");
    if expected
        .lines()
        .nth(1)
        .is_some_and(|s| s.starts_with("Found "))
    {
        let failures = result["failures"].as_array().unwrap().len();
        writeln!(observed, "Found {failures} FAIL, 0 TIMEOUT, 0 NOTRUN.").unwrap();
    }
    for failure in result["failures"].as_array().unwrap() {
        writeln!(
            observed,
            "[FAIL] {}\n  {}",
            failure[0].as_str().unwrap(),
            // Chromium's text baseline doubles literal backslashes.
            failure[1].as_str().unwrap().replace('\\', "\\\\")
        )
        .unwrap();
    }
    observed.push_str("Harness: the test ran to completion.\n\n");
    assert_eq!(observed, expected);
}

#[test]
fn upstream_dom_exception() {
    const SUITE: &str = "webidl/ecmascript-binding/es-exceptions";
    run_wpt(
        SUITE,
        &[
            ("DOMException-constants.any.js", 51),
            ("DOMException-constructor-and-prototype.any.js", 3),
            ("DOMException-constructor-behavior.any.js", 46),
            ("DOMException-is-error.any.js", 1),
        ],
        &[
            "DOMException-custom-bindings.any.js",
            "DOMException-custom-bindings.any-expected.txt",
            "DOMException-stack-accessor.any.js",
            "DOMException-stack-accessor.any-expected.txt",
        ],
        101,
    );
    let read =
        |name: &str| fs::read_to_string(format!("script/tests/upstream/{SUITE}/{name}")).unwrap();
    check_baseline(
        &read("DOMException-custom-bindings.any.js"),
        15,
        &read("DOMException-custom-bindings.any-expected.txt"),
    );
    // Boa implements Error.prototype.stack, Chromium 156 does not. Track
    // exactly which two additional WPT cases pass, without claiming parity.
    let result: serde_json::Value =
        serde_json::from_str(&window_script(&read("DOMException-stack-accessor.any.js"))).unwrap();
    assert_eq!(result["status"], 0);
    assert_eq!(result["count"], 9);
    let baseline = read("DOMException-stack-accessor.any-expected.txt");
    let remaining = baseline.lines().filter_map(|s|s.strip_prefix("[FAIL] ")).filter(|&name| !matches!(name,
        "Error.prototype.stack is an accessor property with correct attributes" |
        "Error.prototype.stack setter installs own data property on DOMException instances")).collect::<Vec<_>>();
    assert_eq!(remaining.len(), 4);
    let actual = result["failures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pair| pair[0].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(actual, remaining);
}

#[test]
fn error_check_uses_native_brand() {
    let result = window_script(
        r#"
    test(() => {
        assert_true(Error.isError(new TypeError()));
        assert_true(Error.isError(new DOMException()));
        assert_false(Error.isError(Object.create(DOMException.prototype)));
        assert_false(Error.isError(Object.create(Error.prototype)));
        assert_false(Error.isError(new Proxy(new Error(), {})));
        assert_false(Error.isError({[Symbol.toStringTag]: "Error"}));
        assert_false(Error.isError());
    }, "Error.isError ignores prototype, proxy and tag");
    "#,
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&result).unwrap(),
        serde_json::json!({"status":0,"count":1,"failures":[]})
    );
}
