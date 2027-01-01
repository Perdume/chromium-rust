// Run Chromium's window tests with actual HTTP script loads and timers.
use super::{
    events::{HARNESS, REPORT},
    modules::serve_raw,
};
use serde_json::{Value, json};
use std::fs;

const FILES: &str = "script/tests/upstream/errors";
const DIR: &str = "/html/webappapis/";
const MODEL: &str = "scripting/processing-model-2";

fn upstream(file: &str, count: usize) {
    let mut page = format!("{DIR}{file}");
    if page.ends_with(".any.js") {
        page = page.replace(".any.js", ".any.html");
    }
    let (title, requests) = serve_raw(&page, |path, _, _, _| {
        let mut mime = "text/javascript";
        let body = match path {
            "/resources/testharness.js" => HARNESS.into(),
            "/resources/testharnessreport.js" => REPORT.into(),
            _ => {
                let file = path.strip_prefix(DIR).unwrap();
                assert!(!file.contains(".."));
                if file.ends_with(".html") {
                    mime = "text/html";
                }
                if let Some(base) = file.strip_suffix(".any.html") {
                    format!(
                        r#"<!doctype html><title>wpt</title><script src="/resources/testharness.js"></script><script src="/resources/testharnessreport.js"></script><script src="/html/webappapis/{base}.any.js"></script>"#
                    )
                } else {
                    let src = fs::read_to_string(format!("{FILES}/{file}")).unwrap();
                    // Map the WPT www1 subdomain to the second loopback host.
                    src.replace(
                        "replace('://', '://www1.')",
                        "replace('127.0.0.1', 'localhost')",
                    )
                }
            }
        };
        ("200 OK".into(), mime.into(), body.into_bytes())
    });
    let result = serde_json::from_str::<Value>(&title)
        .unwrap_or_else(|_| panic!("{page} {title} {requests:?}"));
    assert_eq!(result["count"], count, "{page} {result} {requests:?}");
    assert_eq!(result["status"], 0, "{page} {result}");
    if let Some(name) = file.strip_suffix("-with-hash.html") {
        // Chromium strips the empty fragment in the error URL, while
        // HTMLScriptElement.src keeps it. Check the pinned expected failure.
        let expected =
            fs::read_to_string(format!("{FILES}/{name}-with-hash-expected.txt")).unwrap();
        let failures = result["failures"].as_array().unwrap();
        assert_eq!(failures.len(), 1, "{page}: {result}");
        let test = failures[0][0].as_str().unwrap();
        let message = failures[0][1].as_str().unwrap();
        let port = message
            .split_once("127.0.0.1:")
            .unwrap()
            .1
            .split('/')
            .next()
            .unwrap();
        let normalized = message.replace(&format!("127.0.0.1:{port}"), "web-platform.test:8001");
        assert!(
            expected.contains(&format!("[FAIL] {test}\n  {normalized}\n")),
            "{page}: {result}"
        );
    } else {
        assert_eq!(result["failures"], json!([]), "{page} {requests:?}");
    }
}

#[test]
fn report_error() {
    upstream("scripting/reporterror.any.js", 5);
}

#[test]
fn global_handlers() {
    for (file, count) in [
        ("addEventListener", 1),
        ("window-onerror-event-throw-null", 1),
        ("runtime-error-in-window-onerror", 1),
        ("window-onerror-parse-error", 3),
        ("window-onerror-runtime-error", 3),
        ("window-onerror-runtime-error-throw", 3),
    ] {
        upstream(&format!("{MODEL}/{file}.html"), count);
    }
}

#[test]
fn external_and_inline() {
    for kind in ["compile", "runtime"] {
        for suffix in ["", "-same-origin", "-cross-origin"] {
            upstream(&format!("{MODEL}/{kind}-error{suffix}.html"), 2);
        }
    }
}

#[test]
fn chromium_fragment_baselines() {
    for kind in ["compile", "runtime"] {
        upstream(
            &format!("{MODEL}/{kind}-error-same-origin-with-hash.html"),
            2,
        );
    }
}

#[test]
fn timer_strings() {
    for kind in ["compile", "runtime"] {
        for timer in ["setTimeout", "setInterval"] {
            for (origin, count) in [("in", 2), ("cross-origin", 1)] {
                upstream(
                    &format!("{MODEL}/{kind}-error-{origin}-{timer}.html"),
                    count,
                );
            }
        }
    }
}
#[test]
fn callback_and_microtask() {
    upstream("microtask-queuing/queue-microtask-exceptions.any.js", 1);
    upstream("timers/errors.html", 4);
}

#[test]
fn callback_visibility_depends_on_source_record() {
    let (title, requests) = serve_raw("/callback-errors", |path, _, headers, _| {
        let port = super::network_fetch::header(headers, "host")
            .unwrap()
            .split_once(':')
            .unwrap()
            .1;
        let (mime, body) = match path {
            "/callback-errors" => (
                "text/html",
                format!(
                    r#"<!doctype html><body>
                <script>
                const log=[], tasks=[];
                window.addEventListener('error',e=>{{
                    if(!(e instanceof ErrorEvent && e.isTrusted && e.cancelable))log.push('bad event');
                    if(e.message==='Script error.' && e.error===null && e.filename==='' && !e.lineno && !e.colno)log.push('hidden');
                    else if(e.error===marker && e.filename==='http://localhost:{port}/same.js' && e.lineno===2 && e.colno>0)log.push('visible');
                    else log.push([e.message,e.filename,e.lineno,e.colno].join('@'));
                }});
                const marker={{toString(){{log.push('leak')}}}};
                </script>
                <script src="http://localhost:{port}/same.js"></script>
                <script src="http://localhost:{port}/same.js" crossorigin></script>
                <script>
                const [hidden,visible]=tasks;
                for(let f of tasks){{
                    addEventListener('go',f,{{once:true}});
                    dispatchEvent(new Event('go'));
                    queueMicrotask(f);
                    setTimeout(f,12);
                }}
                setTimeout(()=>document.title=log.join(','),35);
                </script>"#
                ),
            ),
            "/same.js" => (
                "text/javascript\r\nAccess-Control-Allow-Origin: *",
                "tasks.push(function fail(){\n  throw marker;\n});".into(),
            ),
            _ => panic!("{path}"),
        };
        ("200 OK".into(), mime.into(), body.into_bytes())
    });
    assert_eq!(
        title, "hidden,visible,hidden,visible,hidden,visible",
        "{requests:?}"
    );
}

#[test]
fn opaque_nested_callbacks_do_not_expose_values() {
    let (title, requests) = serve_raw("/private", |path, _, headers, _| {
        let port = super::network_fetch::header(headers, "host")
            .unwrap()
            .split_once(':')
            .unwrap()
            .1;
        let (mime, body) = match path {
            "/private" => (
                "text/html",
                format!(
                    r#"<!doctype html><body>
                <script>
                let count=0;
                window.onerror=(m,u,l,c,e)=>{{if(m==='Script error.' && u==='' && !l && !c && e===null)count++}};
                </script>
                <script src="http://localhost:{port}/hidden.js"></script>
                <script>
                setTimeout(()=>nested(),1);
                setTimeout(()=>document.title=String(count),40);
                </script>"#
                ),
            ),
            "/hidden.js" => (
                "text/javascript",
                r#"
                function nested(){throw 'secret'}
                queueMicrotask(()=>reportError({get message(){count=-1000}}));
                setTimeout(eval("()=>{throw 1}"),3);
                setTimeout(Function("throw new Error('private')"),4);
                requestAnimationFrame(()=>{missing_variable});
                new MutationObserver(()=>{throw null}).observe(document.body,{attributes:true});
                document.body.setAttribute('data-x','1');
                "#
                .into(),
            ),
            _ => panic!("{path}"),
        };
        ("200 OK".into(), mime.into(), body.into_bytes())
    });
    assert_eq!(title, "6", "{requests:?}");
}
