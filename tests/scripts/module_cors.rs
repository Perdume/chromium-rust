// Serve pinned module tests from actual loopback origins. Substitute WPT
// variables in .sub files and implement only the header and query operations used.
use super::{
    cors::tls_config,
    events::{HARNESS, REPORT},
    modules::serve_listeners,
    network_fetch::header,
};
use serde_json::json;
use std::{fs, net::TcpListener};

const DIR: &str = "/html/semantics/scripting-1/the-script-element/module/";
const FIXTURES: &str = "script/tests/upstream/modules/module";

fn upstream(name: &str) -> (String, Vec<String>) {
    let http = TcpListener::bind("127.0.0.1:0").unwrap();
    let tls = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = http.local_addr().unwrap().port();
    let secure = tls.local_addr().unwrap().port();
    serve_listeners(
        &format!("{DIR}{name}"),
        "127.0.0.1",
        vec![http, tls],
        Some((secure, tls_config())),
        move |path, method, h, _| {
            assert_eq!(method, "GET");
            let (file, query) = path.split_once('?').unwrap_or((path, ""));
            let mut mime = String::from("text/javascript");
            let params = url::form_urlencoded::parse(query.as_bytes())
                .collect::<std::collections::HashMap<_, _>>();
            let content = match file {
                "/resources/testharness.js" => HARNESS.into(),
                "/resources/testharnessreport.js" => REPORT.into(),
                _ => {
                    let file = file.strip_prefix(DIR).unwrap();
                    assert!(!file.contains(".."));
                    if file == "resources/referrer-checker.py" {
                        mime += "\r\nAccess-Control-Allow-Origin: *";
                        format!(
                            "export const referrer = {};",
                            json!(header(h, "referer").unwrap_or_default())
                        )
                    } else {
                        if file.ends_with(".html") {
                            mime = "text/html".into();
                        }
                        if let Ok(headers) =
                            fs::read_to_string(format!("{FIXTURES}/{file}.headers"))
                        {
                            mime += "\r\n";
                            mime += headers.trim();
                        }
                        if let Some(pipe) = params.get("pipe") {
                            let (k, v) = pipe
                                .strip_prefix("header(")
                                .unwrap()
                                .strip_suffix(')')
                                .unwrap()
                                .split_once(',')
                                .unwrap();
                            assert!(matches!(
                                k,
                                "Access-Control-Allow-Origin" | "Referrer-Policy"
                            ));
                            mime += &format!("\r\n{k}: {v}");
                        }
                        let mut body = fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap();
                        if file.contains(".sub.") {
                            body = body
                                .replace("{{host}}", "127.0.0.1")
                                .replace("{{domains[www]}}", "localhost")
                                .replace("{{domains[www1]}}", "localhost")
                                .replace("{{domains[www2]}}", "localhost")
                                .replace("{{ports[http][0]}}", &port.to_string())
                                .replace("{{ports[https][0]}}", &secure.to_string())
                                .replace(
                                    "{{GET[name]}}",
                                    params.get("name").map_or("", |v| v.as_ref()),
                                );
                        }
                        // Standalone child documents have no WPT parent frame.
                        if file.starts_with("crossorigin-") && file.ends_with(".html") {
                            body += "<script>addEventListener('load',()=>document.title=document._log)</script>";
                        }
                        body
                    }
                }
            };
            ("200 OK".into(), mime, content.into_bytes())
        },
        |_, _| false,
    )
}

#[test]
fn cross_origin_root_and_import() {
    // Read expectations from the original parent document. Run each of
    // the eight children independently while iframe navigation is unavailable.
    let parent = fs::read_to_string(format!("{FIXTURES}/crossorigin.html")).unwrap();
    let mut count = 0;
    for line in parent.lines().filter(|s| s.contains("<iframe id=")) {
        let id = line.split('"').nth(1).unwrap();
        let file = line.split('"').nth(3).unwrap();
        let marker = format!(r#""id": "{id}", "expected": ""#);
        let expected = parent
            .split_once(&marker)
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        let (title, requests) = upstream(file);
        assert_eq!(title, expected, "{file} {requests:?}");
        assert_eq!(requests.len(), 3);
        count += 1;
    }
    assert_eq!(count, 8);
}

#[test]
fn module_referrer() {
    for (name, count) in [
        ("module-import-referrer.html", 4),
        ("referrer-no-referrer.sub.html", 6),
        ("referrer-origin.sub.html", 6),
        ("referrer-unsafe-url.sub.html", 6),
        ("referrer-same-origin.sub.html", 6),
        ("referrer-origin-when-cross-origin.sub.html", 6),
        ("referrer-policy-for-descendants.sub.html", 9),
        ("referrer-strict-policies.sub.html", 1),
    ] {
        let (title, requests) = upstream(name);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&title)
                .unwrap_or_else(|_| panic!("{name} {title} {requests:?}")),
            json!({"count":count,"status":0,"failures":[]}),
            "{name} {requests:?}"
        );
    }
}

#[test]
fn credentials_and_integrity_on_module_graph() {
    let local = TcpListener::bind("127.0.0.1:0").unwrap();
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let doc = format!("http://{}", local.local_addr().unwrap());
    let remote = format!("http://{}", other.local_addr().unwrap());
    let (title, requests) = serve_listeners(
        "/index",
        "127.0.0.1",
        vec![local, other],
        None,
        move |path, method, h, _| {
            assert_eq!(method, "GET");
            if path == "/index" {
                let html=r#"<!doctype html><script>
            const log=[];window.onload=()=>document.title=log.join(" ");
            </script>
            <script type=module crossorigin="Use-Credentials" src="REMOTE/root" onload="log.push('root')"></script>
            <script type=module crossorigin=use-credentials src="REMOTE/wild" onerror="log.push('wild')"></script>
            <script type=module crossorigin=use-credentials src="REMOTE/missing" onerror="log.push('missing')"></script>
            <script type=module crossorigin=use-credentials onerror="log.push('inline')">import 'REMOTE/reject';</script>
            <script type=module src="REMOTE/duplicate" onerror="log.push('duplicate')"></script>
            <script type=module src="REMOTE/mime" onerror="log.push('mime')"></script>
            <script type=module src="REMOTE/sri" integrity="sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=" onerror="log.push('sri')"></script>
            <script type=module>
              const mod=await import('REMOTE/anonymous');
              log.push(mod.default);
              const s=document.createElement("script");
              log.push(s.crossOrigin===null,s.referrerPolicy==="");
              s.crossOrigin="invalid";log.push(s.crossOrigin);
              s.crossOrigin="USE-CREDENTIALS";s.referrerPolicy="NO-REFERRER";
              log.push(s.crossOrigin,s.referrerPolicy);
              s.type="module";s.src="REMOTE/added";s.onerror=()=>log.push("added");document.body.appendChild(s);
            </script><body>"#.replace("REMOTE",&remote);
                return (
                    "200 OK".into(),
                    "text/html\r\nSet-Cookie: private=1; Path=/".into(),
                    html.into_bytes(),
                );
            }
            assert_eq!(header(h, "origin"), Some(doc.as_str()));
            assert_eq!(header(h, "cookie"), None);
            assert_eq!(
                header(h, "host"),
                Some(remote.strip_prefix("http://").unwrap())
            );
            let mut mime = if path == "/value" {
                "application/json"
            } else if path == "/mime" {
                "text/plain"
            } else {
                "text/javascript"
            }
            .to_owned();
            match path {
                "/root" | "/value" => {
                    mime += &format!(
                        "\r\nAccess-Control-Allow-Origin: {doc}\r\nAccess-Control-Allow-Credentials: true"
                    )
                }
                "/duplicate" => {
                    mime += &format!(
                        "\r\nAccess-Control-Allow-Origin: {doc}\r\nAccess-Control-Allow-Origin: {doc}"
                    )
                }
                "/missing" => mime += &format!("\r\nAccess-Control-Allow-Origin: {doc}"),
                _ => mime += "\r\nAccess-Control-Allow-Origin: *",
            }
            let code = match path {
                "/root" => {
                    r#"import value from "./value" with {type:"json"};log.push(value.n);try{await import("./dynamic")}catch(e){log.push(e.name)}"#
                }
                "/value" => r#"{"n":42}"#,
                "/anonymous" => "export default 18",
                "/added" => {
                    assert!(header(h, "referer").is_none());
                    "log.push('unexpected')"
                }
                "/wild" | "/missing" | "/reject" | "/dynamic" | "/duplicate" | "/mime" | "/sri" => {
                    "log.push('unexpected')"
                }
                _ => panic!("{path}"),
            };
            ("200 OK".into(), mime, code.as_bytes().to_vec())
        },
        |_, _| false,
    );
    assert_eq!(
        title,
        "42 TypeError root wild missing inline duplicate mime sri 18 true true anonymous use-credentials no-referrer added",
        "{requests:?}"
    );
    assert_eq!(requests.len(), 12);
}
