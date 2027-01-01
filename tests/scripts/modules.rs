// Serve actual module files over HTTP. This exercises both sides of the
// worker protocol, strict MIME checks, URL resolution, and the module map.
use super::{
    binary,
    events::{HARNESS, REPORT},
};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

type Response = (&'static str, &'static str, String);

fn serve(path: &str, respond: impl Fn(&str) -> Response + Send + 'static) -> (String, Vec<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}{}", listener.local_addr().unwrap(), path);
    listener.set_nonblocking(true).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let stop = done.clone();
    let server = thread::spawn(move || {
        let mut requests = Vec::new();
        while !stop.load(Ordering::SeqCst) {
            let Ok((mut conn, _)) = listener.accept() else {
                thread::sleep(Duration::from_millis(1));
                continue;
            };
            conn.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut input = BufReader::new(&conn).lines();
            let first = input.next().unwrap().unwrap();
            let path = first.split_whitespace().nth(1).unwrap();
            for line in input {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            requests.push(path.to_owned());
            let (status, mime, body) = respond(path);
            write!(conn,"HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\r\n",body.len()).unwrap();
            let _ = conn.write_all(body.as_bytes());
        }
        requests
    });
    let run = Command::new(binary())
        .env("PATH", "")
        .env_remove("DISPLAY")
        .args(["--headless", "--virtual-time-budget=10000", &url])
        .output()
        .unwrap();
    done.store(true, Ordering::SeqCst);
    let requests = server.join().unwrap();
    // Some WPT cases deliberately throw. Their assertions check the
    // window error object identity, script events and order of delivery.
    let expected_exception = path.starts_with("/module/") && path.contains("error-")
        || path == "/module/specifier-error.html";
    let diagnostic = String::from_utf8_lossy(&run.stderr);
    assert!(
        run.status.success()
            && (diagnostic.is_empty()
                || expected_exception
                    && diagnostic.starts_with("script: ")
                    && !diagnostic.contains("JavaScript:")
                    && !diagnostic.contains("panicked")),
        "{path}: {run:?} {requests:?}"
    );
    (
        String::from_utf8(run.stdout)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .to_owned(),
        requests,
    )
}

fn upstream(path: &str) -> Response {
    let mime = if path.ends_with(".html") {
        "text/html"
    } else {
        "text/javascript"
    };
    if let Some(test) = path.strip_prefix("/resources/load-error-events.py?test=") {
        // Response logic of the WPT handler, without a Python dependency.
        assert!(test.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
        return if test.contains("_load") {
            (
                "200 OK",
                mime,
                format!(r#""use strict"; {test}.executed = true;"#),
            )
        } else {
            (
                "404 Not Found",
                mime,
                format!(
                    r#""use strict"; {test}.test.step(function() {{ assert_unreached("404 script should not be executed"); }});"#
                ),
            )
        };
    }
    let path = path.split('?').next().unwrap();
    let body = match path {
        "/module/not_found.js" | "/module/no-such-file.js" | "/module/404.js" => {
            return ("404 Not Found", mime, String::new());
        }
        "/resources/testharness.js" => HARNESS.to_owned(),
        "/resources/testharnessreport.js" => REPORT.to_owned(),
        // Same default delay, MIME and response body as the pinned WPT handler.
        "/module/resources/delayed-modulescript.py" => {
            thread::sleep(Duration::from_millis(500));
            "export let delayedLoaded = true;".into()
        }
        _ => {
            assert!(!path.contains(".."));
            fs::read_to_string(format!("script/tests/upstream/modules{path}")).unwrap()
        }
    };
    ("200 OK", mime, body)
}
#[test]
fn upstream_module_scripts() {
    let cases = &[
        ("module/choice-of-error-2.html", 1),
        ("module/choice-of-error-3.html", 1),
        ("module/compilation-error-1.html", 1),
        ("module/compilation-error-2.html", 1),
        ("module/evaluation-error-1.html", 1),
        ("module/evaluation-error-2.html", 1),
        ("module/evaluation-error-3.html", 1),
        ("module/evaluation-error-4.html", 1),
        ("module/evaluation-error-5.html", 1),
        ("module/fetch-error-1.html", 1),
        ("module/fetch-error-2.html", 1),
        ("module/import-subgraph-404.html", 1),
        ("module/instantiation-error-1.html", 1),
        ("module/instantiation-error-2.html", 1),
        ("module/instantiation-error-6.html", 1),
        ("module/instantiation-error-7.html", 1),
        ("module/instantiation-error-8.html", 1),
        ("module/load-error-events-inline.html", 8),
        ("module/load-error-events.html", 8),
        ("module/specifier-error.html", 1),
        ("module/execorder.html", 6),
        ("module/imports.html", 5),
        ("module/inline-async-onload.html", 1),
        ("module/inline-defer-onload.html", 1),
        ("module/inline-no-async-onload.html", 1),
        ("module/late-namespace-request.html", 1),
        ("module/late-star-export-request.html", 1),
        ("module/module-vs-script-1.html", 1),
        ("module/module-vs-script-2.html", 1),
        ("module/nested-imports.html", 1),
        ("module/nomodule-attribute.html", 1),
        ("module/script-for-event.html", 18),
        ("module/single-evaluation-1.html", 1),
        ("module/single-evaluation-2.html", 1),
        ("module/type.html", 5),
        ("nomodule-set-on-external-module-script.html", 1),
        ("nomodule-set-on-inline-module-script.html", 1),
    ];
    let mut total = 0;
    for &(file, count) in cases {
        let (result, requests) = serve(&format!("/{file}"), upstream);
        let status = serde_json::from_str::<serde_json::Value>(&result).ok();
        assert_eq!(
            status,
            Some(serde_json::json!({"status":0,"count":count,"failures":[]})),
            "{file}: {result} {requests:?}"
        );
        if file.contains("single-evaluation") {
            for name in ["/module/this.js", "/module/this-nested.js"] {
                assert_eq!(requests.iter().filter(|s| *s == name).count(), 1);
            }
        }
        total += count;
    }
    assert_eq!(total, 81);
}

#[test]
fn shared_bindings_url_resolution_json_and_utf8() {
    let (title, paths) = serve("/index.html", |path| {
        let (mime, body) = match path {
            "/index.html" => (
                "text/html",
                r#"<!doctype html><base href="/app/">
            <script>window.log=[];window.onload=()=>document.title=log.join(" ");</script>
            <script type="module">
            import {increment} from "./sub/main.js";
            import json from "./value" with { type: "json" };
            increment();
            const shared=await import("./sub/../state.js");
            const again=await import("./value",{with:{type:"json"}});
            log.push(shared.count,json.name,again.default===json);
            </script>
            <script type="module" src="sub/main.js" onload="log.push('load')"></script>"#,
            ),
            "/app/sub/main.js" => (
                "application/javascript; charset=windows-1252",
                r#"﻿import {inc} from "../state.js";
                export {inc as increment};
                log.push("한글",import.meta.url.endsWith("/app/sub/main.js"),import.meta.resolve("../state.js").endsWith("/app/state.js"));
                try{import.meta.resolve("bare")}catch(e){log.push(e.name)}"#,
            ),
            "/app/state.js" => (
                "text/javascript",
                "export let count=0;export function inc(){count++}",
            ),
            "/app/value" => ("application/example+json", r#"{"name":"json"}"#),
            _ => panic!("unexpected request {path}"),
        };
        ("200 OK", mime, body.into())
    });
    assert_eq!(title, "한글 true true TypeError 1 json true load");
    assert_eq!(paths.len(), 4, "{paths:?}");
}

#[test]
fn refused_modules_do_not_execute_or_follow_redirects() {
    let (title, requests) = serve("/index.html", |path| {
        match path{
        "/index.html"=>("200 OK","text/html",r#"<!doctype html>
        <script>window.log=[];window.onload=()=>document.title=log.join(" ");</script>
        <script type=module src="wrong.js" onerror="log.push('mime')"></script>
        <script type=module src="redirect.js" onerror="log.push('redirect')"></script>
        <script type=module src="missing.js" onerror="log.push('status')"></script>
        <script type=module src="blocked.js" integrity="bad" onerror="log.push('integrity')"></script>
        <script type=module>
        for(const name of ['external','file:///fixture.mjs','data:text/javascript,log.push(1)','https://example.invalid/denied','./json']){
            try{await import(name);log.push('unexpected')}catch(e){log.push(e.name)}
        }
        </script>"#.into()),
        "/wrong.js"=>("200 OK","text/plain","log.push('unsafe')".into()),
        "/redirect.js"=>("302 Found\r\nLocation: /blocked.js","application/javascript","".into()),
        "/missing.js"=>("404 Not Found","text/javascript","log.push('unsafe')".into()),
        "/json"=>("200 OK","application/json","log.push('unsafe')".into()),
        _=>panic!("unexpected request {path}"),
    }
    });
    assert_eq!(
        title,
        "mime redirect status integrity TypeError TypeError TypeError TypeError TypeError"
    );
    assert_eq!(
        requests,
        [
            "/index.html",
            "/wrong.js",
            "/redirect.js",
            "/missing.js",
            "/json"
        ]
    );
}

#[test]
fn dynamic_import_from_external_classic_and_timer() {
    let (title, requests) = serve("/index.html", |path| match path {
        "/index.html" => (
            "200 OK",
            "text/html",
            r#"<script src="dir/main.js"></script>"#.into(),
        ),
        "/dir/main.js" => (
            "200 OK",
            "text/javascript",
            r#"setTimeout(async()=>{
           const m=await import("./answer.js");document.title=m.answer;
        },20);"#
                .into(),
        ),
        "/dir/answer.js" => (
            "200 OK",
            "text/javascript",
            "export const answer='done'".into(),
        ),
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(title, "done");
    assert_eq!(requests.len(), 3);
}

#[test]
#[ignore = "Known differences in module diagnostics and error selection"]
fn outstanding_module_errors() {
    let cases = [
        "module/choice-of-error-1.html",
        "module/instantiation-error-3.html",
        "module/instantiation-error-4.html",
        "module/instantiation-error-5.html",
    ];
    let mut failures = Vec::new();
    for file in cases {
        let (result, _) = serve(&format!("/{file}"), upstream);
        let status = serde_json::from_str::<serde_json::Value>(&result).ok();
        if status != Some(serde_json::json!({"status":0,"count":1,"failures":[]})) {
            failures.push((file, result))
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn example_updates_contrast_after_a_click() {
    let (title, requests) = serve("/index.html", |path| match path {
        "/index.html" => (
            "200 OK",
            "text/html",
            format!(
                "{}{}",
                include_str!("../../examples/modules/index.html"),
                r#"
            <script>window.onload=()=>{
                const initial=document.getElementById('ratio').textContent;
                document.getElementById('choices').children[2].click();
                document.title=[initial,document.title,document.getElementById('result').textContent].join(' / ');
            }</script>"#
            ),
        ),
        "/colors.json" => (
            "200 OK",
            "application/json",
            include_str!("../../examples/modules/colors.json").into(),
        ),
        "/main.js" => (
            "200 OK",
            "text/javascript",
            include_str!("../../examples/modules/main.js").into(),
        ),
        "/contrast.js" => (
            "200 OK",
            "text/javascript",
            include_str!("../../examples/modules/contrast.js").into(),
        ),
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(title, "8.31 : 1 / 귤빛 · 글자색 고르기 / AA 기준 미달");
    assert_eq!(requests.len(), 4);
}
