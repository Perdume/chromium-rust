// Serve actual module files over HTTP. This exercises both sides of the
// worker protocol, strict MIME checks, URL resolution, and the module map.
use super::{
    binary,
    events::{HARNESS, REPORT},
};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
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
    serve_raw(path, move |path, _, _, _| {
        let (status, mime, body) = respond(path);
        (status.to_owned(), mime.to_owned(), body.into_bytes())
    })
}
pub(super) fn serve_raw(
    path: &str,
    respond: impl Fn(&str, &str, &[String], &[u8]) -> (String, String, Vec<u8>) + Send + 'static,
) -> (String, Vec<String>) {
    serve_with_streams(path, respond, |_, _| false)
}
pub(super) fn serve_with_streams(
    path: &str,
    respond: impl Fn(&str, &str, &[String], &[u8]) -> (String, String, Vec<u8>) + Send + 'static,
    stream: impl Fn(&str, &mut std::net::TcpStream) -> bool + Send + 'static,
) -> (String, Vec<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    serve_listeners(path, "127.0.0.1", vec![listener], None, respond, stream)
}

pub(super) fn serve_listeners(
    path: &str,
    host: &str,
    listeners: Vec<TcpListener>,
    tls: Option<(u16, Arc<rustls::ServerConfig>)>,
    respond: impl Fn(&str, &str, &[String], &[u8]) -> (String, String, Vec<u8>) + Send + 'static,
    stream: impl Fn(&str, &mut std::net::TcpStream) -> bool + Send + 'static,
) -> (String, Vec<String>) {
    let url = format!(
        "http://{host}:{}{path}",
        listeners[0].local_addr().unwrap().port()
    );
    for listener in &listeners {
        listener.set_nonblocking(true).unwrap();
    }
    let done = Arc::new(AtomicBool::new(false));
    let stop = done.clone();
    let encrypted = tls.is_some();
    let server = thread::spawn(move || {
        let mut requests = Vec::new();
        while !stop.load(Ordering::SeqCst) {
            let Some((mut conn, _)) = listeners.iter().find_map(|l| l.accept().ok()) else {
                thread::sleep(Duration::from_millis(1));
                continue;
            };
            conn.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut secure = if let Some((port, config)) = &tls
                && conn.local_addr().unwrap().port() == *port
            {
                Some(rustls::StreamOwned::new(
                    rustls::ServerConnection::new(config.clone()).unwrap(),
                    conn.try_clone().unwrap(),
                ))
            } else {
                None
            };
            let channel: &mut dyn Read = match &mut secure {
                Some(s) => s,
                None => &mut conn,
            };
            let mut reader = BufReader::new(&mut *channel);
            let mut input = (&mut reader).lines();
            let first = input.next().unwrap().unwrap();
            let path = first.split_whitespace().nth(1).unwrap();
            let method = first.split_whitespace().next().unwrap();
            let headers = input
                .map(Result::unwrap)
                .take_while(|line| !line.is_empty())
                .collect::<Vec<_>>();
            requests.push(path.to_owned());
            let len = headers
                .iter()
                .filter_map(|s| s.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .map_or(0, |(_, v)| v.trim().parse::<usize>().unwrap());
            assert!(len <= 4_000_000);
            let mut bytes = vec![0; len];
            reader.read_exact(&mut bytes).unwrap();
            drop(reader);
            if secure.is_none() && stream(path, &mut conn) {
                continue;
            }
            let channel: &mut dyn Write = match &mut secure {
                Some(s) => s,
                None => &mut conn,
            };
            let (status, mime, body) = respond(path, method, &headers, &bytes);
            write!(channel,"HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\r\n",body.len()).unwrap();
            if method != "HEAD" {
                let _ = channel.write_all(&body);
            }
        }
        requests
    });
    let mut command = Command::new(binary());
    if encrypted {
        command.env(
            "SSL_CERT_FILE",
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/scripts/tls/ca.pem"),
        );
    }
    let run = command
        .env("PATH", "")
        .env_remove("DISPLAY")
        .args(["--headless", "--virtual-time-budget=10000", &url])
        .output()
        .unwrap();
    done.store(true, Ordering::SeqCst);
    let requests = server.join().unwrap();
    // Some WPT cases deliberately throw. Their assertions check the
    // window error object identity, script events and order of delivery.
    let cors_exception = path.contains("/module/crossorigin-") && path.ends_with("-same.sub.html");
    let expected_exception = cors_exception
        || path.ends_with("/muted-errors.sub.html")
        || path == "/visible-errors"
        || path.starts_with("/html/webappapis/")
        || path == "/callback-errors"
        || path.starts_with("/module/") && path.contains("error-")
        || path == "/module/specifier-error.html"
        || path == "/import-maps/multiple-import-maps/with-errors.html"
        || path == "/import-maps/not-as-classic-script.html";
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
        ("module/choice-of-error-1.html", 1),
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
        ("module/instantiation-error-3.html", 1),
        ("module/instantiation-error-4.html", 1),
        ("module/instantiation-error-5.html", 1),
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
    assert_eq!(total, 85);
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
fn refused_modules_do_not_execute_or_follow_disallowed_redirects() {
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
        "/redirect.js"=>("302 Found\r\nLocation: https://example.invalid/blocked.js","application/javascript","".into()),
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

#[test]
fn module_failure_filename_identity_and_fetch_priority() {
    let (title, paths) = serve("/module/error-order.html", |path| {
        let source = match path {
            "/module/error-order.html" => {
                return (
                    "200 OK",
                    "text/html",
                    r#"
            <script>
            window.log=[]; window.errors=[];
            addEventListener('error',e=>{
                log.push(e.filename.split('/').pop(),e.error.name);
                errors.push(e.error);
            });
            window.onload=()=>document.title=log.join(" ");
            </script>
            <script type=module src="mixed.js" onerror="log.push('fetch')"></script>
            <script type=module src="a.js"></script>
            <script type=module src="b.js"></script>
            <script type=module>
            for(const [i,name] of ['./a.js','./b.js'].entries()){
                try{await import(name)}catch(e){log.push(e===errors[i])}
            }
            </script>"#
                        .into(),
                );
            }
            "/module/mixed.js" => "import './bad.js?1'; import './404.js'",
            "/module/404.js" => return ("404 Not Found", "text/javascript", String::new()),
            "/module/a.js" => "import './b.js'; import './bad.js?1'",
            "/module/b.js" => "import './a.js'; import './bad.js?2'",
            "/module/bad.js?1" | "/module/bad.js?2" => "export const = 1;",
            _ => panic!("unexpected request {path}"),
        };
        ("200 OK", "text/javascript", source.into())
    });
    assert_eq!(
        title,
        "fetch bad.js?2 SyntaxError bad.js?1 SyntaxError true true"
    );
    assert_eq!(paths.len(), 7, "{paths:?}");
}

#[test]
fn named_import_and_reexport_diagnostics() {
    let (title, _) = serve("/module/error-bindings.html", |path| {
        let source = match path {
            "/module/error-bindings.html" => {
                return (
                    "200 OK",
                    "text/html",
                    r#"
            <script>
            window.log=[];
            addEventListener('error',e=>log.push(e.filename.split('/').pop(),e.error.message));
            window.onload=()=>document.title=log.join(' | ');
            </script>
            <script type=module src="root.js"></script>
            <script type=module>
            for(const name of ['./a.js','./conflict.js','./default.js']){
                try{await import(name)}catch(e){log.push(e.message)}
            }
            </script>"#
                        .into(),
                );
            }
            "/module/root.js" => "import './sub.js'; log.push('unexpected')",
            "/module/sub.js" => "export {blue as green} from './x.js'",
            "/module/a.js" => "export {bar as foo} from './b.js'",
            "/module/b.js" => "export {foo as bar} from './a.js'",
            "/module/conflict.js" => "import {x as y} from './star.js'",
            "/module/default.js" => "import d from './star.js'",
            "/module/star.js" => "export * from './x.js';export * from './other.js'",
            "/module/x.js" | "/module/other.js" => "export const x = 1;export default 2;",
            _ => panic!("unexpected request {path}"),
        };
        ("200 OK", "text/javascript", source.into())
    });
    assert_eq!(
        title,
        [
            "sub.js",
            "The requested module './x.js' does not provide an export named 'blue'",
            "Detected cycle while resolving name 'bar' in './b.js'",
            "The requested module './star.js' contains conflicting star exports for name 'x'",
            "The requested module './star.js' does not provide an export named 'default'",
        ]
        .join(" | ")
    );
}

#[test]
fn multiple_star_paths_to_one_live_binding() {
    let (title, paths) = serve("/index.html", |path| {
        let source = match path {
            "/index.html" => {
                return (
                    "200 OK",
                    "text/html",
                    r#"
            <script type=module>
            import {count,bump} from './both.js';
            bump(); document.title=String(count);
            </script>"#
                        .into(),
                );
            }
            "/both.js" => "export * from './left.js';export * from './right.js'",
            "/left.js" => "export {n as count, bump} from './state.js'",
            "/right.js" => {
                "import {n as a, bump} from './sub/../state.js';export {a as count, bump}"
            }
            "/state.js" => "export let n = 40;export function bump(){n+=2}",
            _ => panic!("unexpected request {path}"),
        };
        ("200 OK", "text/javascript", source.into())
    });
    assert_eq!(title, "42");
    assert_eq!(paths.len(), 5, "{paths:?}");
}

#[test]
fn throwing_a_caught_fetch_rejection_is_an_execution_error() {
    let (title, _) = serve("/module/error-rethrow.html", |path| {
        match path {
        "/module/error-rethrow.html" => ("200 OK","text/html",r#"
        <script>
            window.log=[];
            window.onerror=(m,f,l,c,e)=>log.push(e===window.caught);
            window.onload=()=>document.title=log.join(" ");
        </script>
        <script type=module src="main.js" onerror="log.push('fetch')" onload="log.push('load')"></script>"#.into()),
        "/module/main.js" => ("200 OK","text/javascript",
            "try {await import('./404.js')} catch(e) {window.caught=e;throw e;}".into()),
        "/module/404.js" => ("404 Not Found","text/javascript",String::new()),
        _ => panic!("unexpected request {path}"),
    }
    });
    assert_eq!(title, "true load");
}

fn import_map_resource(path: &str) -> Response {
    if path.starts_with("/resources/") {
        return upstream(path);
    }
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    assert!(path.starts_with("/import-maps/") && !path.contains(".."));
    let mut body = fs::read_to_string(format!("script/tests/upstream{path}")).unwrap();
    let mime = if path.ends_with(".html") {
        "text/html"
    } else {
        "text/javascript"
    };
    if let Some(name) = query.strip_prefix("pipe=sub&name=") {
        assert!(name.bytes().all(|b| b.is_ascii_alphanumeric()));
        body = body.replace("{{GET[name]}}", name);
    } else if query == "pipe=trickle(d1)" {
        thread::sleep(Duration::from_secs(1));
    } else {
        assert!(query.is_empty());
    }
    ("200 OK", mime, body)
}

#[test]
fn upstream_import_maps() {
    let cases = &[
        ("acquiring/dynamic-import.html", 2),
        ("acquiring/script-tag-inline.html", 1),
        ("acquiring/script-tag.html", 1),
        ("dynamic-module-map-key.html", 5),
        ("external-import-map-errors.html", 3),
        ("module-map-key.html", 1),
        ("multiple-import-maps/basic.html", 1),
        ("multiple-import-maps/conflict-first-persists.html", 3),
        ("multiple-import-maps/exact-url-scope-immutability.html", 1),
        ("multiple-import-maps/scope-ordering-reverse.html", 1),
        ("multiple-import-maps/scope-ordering.html", 1),
        ("multiple-import-maps/url-resolution-conflict.html", 1),
        ("multiple-import-maps/with-errors.html", 1),
        ("not-as-classic-script.html", 5),
        ("script-supports-importmap.html", 2),
        ("static-after-innerText.html", 1),
        ("static-integrity.html", 5),
    ];
    let mut total = 0;
    for &(name, count) in cases {
        let (title, requests) = serve(&format!("/import-maps/{name}"), import_map_resource);
        let result = serde_json::from_str::<serde_json::Value>(&title).ok();
        assert_eq!(
            result,
            Some(serde_json::json!({"status":0,"count":count,"failures":[]})),
            "{name}: {title} {requests:?}"
        );
        if name == "external-import-map-errors.html" {
            assert_eq!(
                requests.len(),
                3,
                "external import maps must not be fetched"
            );
        }
        if name.contains("exact-url-scope") {
            assert!(!requests.iter().any(|s| s.contains("evil")));
        }
        total += count;
    }
    assert_eq!(total, 35);
}

#[test]
fn scope_prefix_json_and_normalized_cache_key() {
    let (title, requests) = serve("/index.html", |path| {
        let (mime, body) = match path {
            "/index.html" => (
                "text/html",
                r#"<base href="/app/">
            <script type="IMPORTMAP">{
              "imports":{"lib/":"./lib/","config":"./common.json","./blocked.js":null,"escape":"https://example.invalid/test.js"},
              "scopes":{"./lib/":{"config":"./lib/config.json"}}
            }</script>
            <script type=module>
              import {version,path} from "lib/index.js";
              const shared=await import("./lib/index.js");
              const values=[version,path,shared.version,import.meta.resolve("config").endsWith("/app/common.json")];
              for(const name of ["lib/../private.js","./blocked.js","escape"]) {
                try{await import(name)}catch(e){values.push(e.name)}
              }
              document.title=values.join(" ");
            </script>"#,
            ),
            "/app/lib/index.js" => (
                "text/javascript",
                r#"
              import data from "config" with {type:"json"};
              export const version=data.version;
              export const path=new URL(import.meta.resolve("config")).pathname;"#,
            ),
            "/app/lib/config.json" => ("application/json", r#"{"version":7}"#),
            _ => panic!("unexpected request {path}"),
        };
        ("200 OK", mime, body.into())
    });
    assert_eq!(
        title,
        "7 /app/lib/config.json 7 true TypeError TypeError TypeError"
    );
    assert_eq!(requests.len(), 3);
}

#[test]
fn module_integrity_checks_final_url_and_element_override() {
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    use sha2::{Digest, Sha384};
    let bytes = "log.push('ok')";
    let hash = BASE64_STANDARD.encode(Sha384::digest(bytes.as_bytes()));
    let (title, _) = serve("/index.html", move |path| match path {
        "/index.html" => (
            "200 OK",
            "text/html",
            format!(
                r#"
          <script>window.log=[];window.onload=()=>document.title=log.join(" ");</script>
          <script type=importmap>{{
            "imports":{{"pass":"./ok.js","fail":"./bad.js"}},
            "integrity":{{"./ok.js":"sha384-{hash}","./bad.js":"sha384-foobar","./explicit.js":"sha384-foobar","./empty.js":"sha384-foobar","./dyn.js":"sha384-foobar"}}
          }}</script>
          <script type=module>
          await import("pass");
          try {{await import("fail")}} catch(e){{log.push(e.name)}}
          </script>
          <script type=module src="explicit.js" integrity="sha384-{hash}"></script>
          <script type=module src="empty.js" integrity=""></script>
          <script type=module src="reject.js" integrity="sha384-foobar" onerror="log.push('blocked')"></script>
          <script type=module>
          const s=document.createElement("script");
          s.type="module";s.src="./dyn.js";s.integrity="sha384-{hash}";
          s.onload=()=>log.push('load');document.head.appendChild(s);
          </script>"#
            ),
        ),
        "/ok.js" | "/bad.js" | "/explicit.js" | "/empty.js" | "/reject.js" | "/dyn.js" => {
            ("200 OK", "text/javascript", bytes.into())
        }
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(title, "ok TypeError ok ok blocked ok load");
}

#[test]
fn inline_static_imports_are_resolved_at_preparation() {
    let (title, requests) = serve("/index.html", |path| {
        match path {
        "/index.html"=>("200 OK","text/html",r#"
          <script>window.log=[];window.onload=()=>document.title=log.join(' ');</script>
          <script type=module>import './original.js';log.push(document.readyState);</script>
          <script type=importmap>{"imports":{"./original.js":"./replacement.js","extra":"./extra.js"}}</script>
          <script type=module>import 'extra';</script>"#.into()),
        "/original.js"|"/replacement.js"|"/extra.js"=>("200 OK","text/javascript",format!("log.push('{path}');")),
        _=>panic!("unexpected request {path}"),
    }
    });
    assert_eq!(title, "/original.js interactive /extra.js", "{requests:?}");
}

#[test]
fn changing_base_only_affects_later_import_maps() {
    let (title, paths) = serve("/index.html", |path| match path {
        "/index.html" => (
            "200 OK",
            "text/html",
            r#"
            <base href="data:text/plain,not-allowed">
            <base href="/ignored/">
            <script type=importmap>{"imports":{"one":"./first.js"}}</script>
            <script>
            const initial=document.baseURI===document.documentURI;
            const base=document.querySelector("base");
            base.setAttribute("href","/next/");
            const script=document.createElement("script");
            script.type="importmap";
            script.textContent=JSON.stringify({imports:{two:"./second.js"}});
            document.head.appendChild(script);
            const path=new URL(script.baseURI).pathname;
            base.remove();
            </script>
            <script type=module>
              import x from "one"; import y from "two";
              document.title=[initial,path,new URL(document.baseURI).pathname,x,y].join(" ");
            </script>"#
                .into(),
        ),
        "/first.js" => ("200 OK", "text/javascript", "export default 1;".into()),
        "/next/second.js" => ("200 OK", "text/javascript", "export default 2;".into()),
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(title, "true /next/ /ignored/ 1 2");
    assert_eq!(paths.len(), 3);
}

#[test]
fn classic_script_integrity_is_independent_of_import_maps() {
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    use sha2::{Digest, Sha256};
    let code = "log.push('ran');";
    let hash = BASE64_STANDARD.encode(Sha256::digest(code.as_bytes()));
    let (title, requests) = serve("/index.html", move |path| match path {
        "/index.html" => (
            "200 OK",
            "text/html",
            format!(
                r#"
          <script>window.log=[];window.onload=()=>document.title=log.join(' ');</script>
          <script type=importmap>{{"integrity":{{"./plain.js":"sha256-abc"}}}}</script>
          <script src="plain.js"></script>
          <script src="valid.js" integrity="sha256-{hash}" onload="log.push('load')"></script>
          <script src="invalid.js" integrity="sha256-abc" onerror="log.push('blocked')"></script>
          <script src="empty.js" onload="log.push('empty')"></script>
          <script>
          for (const [file,integrity] of [['ok.js','sha256-{hash}'],['fail.js','sha256-abc']]) {{
            const s=document.createElement('script');
            s.src=file;s.integrity=integrity;
            s.onload=()=>log.push('dynamic');s.onerror=()=>log.push('error');
            document.head.appendChild(s);
          }}
          </script>"#
            ),
        ),
        "/plain.js" | "/valid.js" | "/invalid.js" | "/ok.js" | "/fail.js" => {
            ("200 OK", "text/javascript", code.into())
        }
        "/empty.js" => ("200 OK", "text/javascript", String::new()),
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(
        title, "ran ran load blocked empty ran dynamic error",
        "{requests:?}"
    );
}
