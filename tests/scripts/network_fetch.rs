// Real HTTP and the distributed JS worker, using original WPT assertions.
// The local server implements only the response shapes used by these files.
// trickle.py is served as one buffered response, without inter-chunk delays.
use super::{
    events::{HARNESS, REPORT},
    file_api::passing,
    modules::serve_raw,
};
use serde_json::json;
use std::fs;
type Reply = (String, String, Vec<u8>);

fn reply(mime: &str, body: impl Into<Vec<u8>>) -> Reply {
    ("200 OK".into(), mime.into(), body.into())
}
fn header<'a>(headers: &'a [String], name: &str) -> Option<&'a str> {
    headers.iter().find_map(|h| {
        let (key, value) = h.split_once(':')?;
        key.eq_ignore_ascii_case(name).then_some(value.trim())
    })
}
fn resource(path: &str, _method: &str, headers: &[String]) -> Reply {
    let (file, query) = path.split_once('?').unwrap_or((path, ""));
    match file {
        "/harness.js" => reply("text/javascript", HARNESS),
        "/fetch/api/resources/data.json" => reply("application/json", r#"{"key": "value"}"#),
        "/fetch/api/cors/resources/not-cors-safelisted.json" => reply(
            "application/json",
            include_str!(
                "../../script/tests/upstream/fetch/api/cors/resources/not-cors-safelisted.json"
            ),
        ),
        "/fetch/api/resources/top.txt" | "/fetch/api/request/hello.txt" => {
            reply("text/plain", "hello")
        }
        "/fetch/api/resources/trickle.py" => reply(
            "text/plain",
            "TEST_TRICKLE\n".repeat(if query.contains("count=100") { 100 } else { 2 }),
        ),
        "/fetch/api/resources/inspect-headers.py" => {
            let name = query.strip_prefix("headers=").unwrap();
            let value = header(headers, name).unwrap();
            reply(&format!("text/plain\r\nX-Request-{name}: {value}"), "")
        }
        "/fetch/api/resources/status.py" => {
            let params = url::form_urlencoded::parse(query.as_bytes())
                .collect::<std::collections::HashMap<_, _>>();
            let mime = params.get("type").map_or("text/plain", |v| v.as_ref());
            let code = &params["code"];
            let mut bytes = vec![];
            if code == "200" {
                let mut data = query.split_once("content=").unwrap().1;
                while !data.is_empty() {
                    if let Some(rest) = data.strip_prefix('%') {
                        bytes.push(u8::from_str_radix(&rest[..2], 16).unwrap());
                        data = &rest[2..];
                    } else {
                        bytes.push(data.as_bytes()[0]);
                        data = &data[1..];
                    }
                }
            }
            (format!("{code} test"), mime.into(), bytes)
        }
        _ => panic!("unexpected request {path}"),
    }
}

fn fixture(path: &str, count: usize) {
    let file = std::path::Path::new("script/tests/upstream/fetch/api").join(path);
    let source = fs::read_to_string(&file).unwrap();
    let mut page = format!(
        r#"<!doctype html><body><script src="/harness.js"></script><script>{REPORT}</script>"#
    );
    for helper in source
        .lines()
        .filter_map(|s| s.strip_prefix("// META: script="))
    {
        let js = fs::read_to_string(file.parent().unwrap().join(helper)).unwrap();
        page += &format!("<script>{js}</script>");
    }
    page += &format!("<script>{source}</script>");
    let (title, requests) = serve_raw(
        &format!("/fetch/api/{path}.html"),
        move |url, method, headers| {
            if url.ends_with(".html") {
                reply("text/html", page.clone())
            } else {
                resource(url, method, headers)
            }
        },
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&title)
            .unwrap_or_else(|_| panic!("{path} {title} {requests:?}")),
        json!({"status":0,"count":count,"failures":[]}),
        "{path} {requests:?}"
    );
}
#[test]
fn upstream_schemes() {
    passing(
        &[
            ("fetch/api/basic/scheme-about.any.js", 7),
            ("fetch/api/basic/scheme-data.any.js", 8),
            ("fetch/api/basic/request-head.any.js", 1),
        ],
        16,
    );
}
#[test]
fn upstream_requests() {
    fixture("request/request-init-priority.any.js", 8);
    fixture("headers/headers-no-cors.any.js", 27);
}
#[test]
fn upstream_responses() {
    for (name, count) in [
        ("cancel-stream", 7),
        ("clone", 21),
        ("stream-disturbed-1", 12),
        ("stream-disturbed-2", 12),
        ("stream-disturbed-3", 12),
        ("stream-disturbed-4", 12),
        ("stream-disturbed-5", 12),
    ] {
        fixture(&format!("response/response-{name}.any.js"), count);
    }
}
#[test]
fn upstream_null_body() {
    fixture("basic/response-null-body.any.js", 11);
}
#[test]
fn upstream_utf8() {
    fixture("basic/text-utf8.any.js", 30);
}
#[test]
fn upstream_accept() {
    fixture("basic/accept-header.any.js", 4);
}

#[test]
fn redirect_integrity_and_filtered_headers() {
    let (title, requests) = serve_raw("/index.html", |path, method, headers| {
        assert_eq!(method, "GET");
        assert!(header(headers, "cookie").is_none());
        match path {
            "/index.html" => reply(
                "text/html\r\nSet-Cookie: secret=yes; Path=/",
                r#"<!doctype html><body><script>
            async function run(){
                const denied=async (url,init)=>{
                    try {await fetch(url,init)}catch(e){if(e instanceof TypeError)return}
                    throw new Error("should reject "+url);
                };
                const c=new AbortController(), token={};
                const p=fetch("/aborted",{signal:c.signal});
                c.abort(token);
                if(await p.catch(e=>e)!==token) throw new Error("abort");
                if(await fetch("/preaborted",{signal:c.signal}).catch(e=>e)!==token) throw new Error("preabort");
                await denied("file:///etc/hosts");
                await denied("http://other.invalid/");
                await denied("/outside");
                await denied("/go",{redirect:"error"});
                await denied("/body",{integrity:"sha256-aaaa"});
                const m=await fetch("/go",{redirect:"manual"});
                if(m.type!=="opaqueredirect"||m.status!==0||m.body!==null||m.headers.has("location"))throw new Error("manual");
                const r=await fetch(new Request("/go#private",{integrity:"sha256-LPJNul+wow4m6DsqxbninhsWHlwfp0JecwQzYpOLmCQ="}));
                const copy=r.clone();
                let immutable=false;
                try {copy.headers.set("x","b")}catch(e){immutable=e instanceof TypeError}
                if(!immutable||copy.headers.has("set-cookie")||copy.headers.get("x")!=="a, b")throw new Error("headers");
                if(!copy.redirected||!r.url.endsWith("/body")||r.url!==copy.url) throw new Error("url");
                const err=await fetch("/missing");
                if(err.ok||err.status!==404||await err.text()!=="missing") throw new Error("http status");
                return [r.type,r.statusText,await r.text(),await copy.text()].join("-");
            }
            run().then(v=>document.title=v,e=>document.title="error "+e);
            </script>"#,
            ),
            "/go" => (
                "302 Found".into(),
                "text/plain\r\nLocation: /body#fragment".into(),
                vec![],
            ),
            "/outside" => (
                "302 Found".into(),
                "text/plain\r\nLocation: https://other.invalid/".into(),
                vec![],
            ),
            "/body" => reply(
                "text/plain\r\nSet-Cookie: secret=yes\r\nX: a\r\nX: b",
                "hello",
            ),
            "/missing" => (
                "404 Not Found".into(),
                "text/plain".into(),
                b"missing".to_vec(),
            ),
            _ => panic!("unexpected request {path}"),
        }
    });
    assert_eq!(title, "basic-OK-hello-hello", "{requests:?}");
    assert_eq!(
        requests,
        [
            "/index.html",
            "/outside",
            "/go",
            "/body",
            "/go",
            "/go",
            "/body",
            "/missing"
        ]
    );
}
