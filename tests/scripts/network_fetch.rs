// Real HTTP and the distributed JS worker, using original WPT assertions.
// The local server implements only the response shapes used by these files.
// The stream cases use separate socket writes with the original WPT delays.
use super::{
    events::{HARNESS, REPORT},
    file_api::passing,
    modules::{serve_raw, serve_with_streams},
};
use serde_json::json;
use std::{fs, io::Write, net::TcpStream, thread, time::Duration};
type Reply = (String, String, Vec<u8>);

fn reply(mime: &str, body: impl Into<Vec<u8>>) -> Reply {
    ("200 OK".into(), mime.into(), body.into())
}
pub(super) fn header<'a>(headers: &'a [String], name: &str) -> Option<&'a str> {
    headers.iter().find_map(|h| {
        let (key, value) = h.split_once(':')?;
        key.eq_ignore_ascii_case(name).then_some(value.trim())
    })
}
fn resource(path: &str, method: &str, headers: &[String], body: &[u8]) -> Reply {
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
        "/fetch/api/resources/inspect-headers.py" => {
            let params = url::form_urlencoded::parse(query.as_bytes())
                .collect::<std::collections::HashMap<_, _>>();
            let mut mime = "text/plain".to_string();
            for name in params["headers"].split('|') {
                if let Some(value) = header(headers, name) {
                    mime += &format!("\r\nX-Request-{name}: {value}");
                }
            }
            reply(&mime, "")
        }
        "/fetch/api/resources/echo-content.py" | "/fetch/api/resources/method.py" => {
            let mut mime = format!("text/plain\r\nX-Request-Method: {method}");
            for name in [
                "content-length",
                "content-type",
                "content-encoding",
                "content-language",
                "content-location",
            ] {
                let value = header(headers, name).unwrap_or("NO");
                mime += &format!("\r\nX-Request-{name}: {value}");
            }
            reply(&mime, body)
        }
        "/fetch/api/resources/clean-stash.py" => reply("text/plain", "0"),
        "/fetch/api/resources/redirect.py" => {
            // The pinned WPT handler increments a per-token counter. This
            // isolated server carries the count in the redirect URL.
            let params = url::form_urlencoded::parse(query.as_bytes())
                .collect::<std::collections::HashMap<_, _>>();
            let count = params.get("count").map_or(0, |s| s.parse::<u32>().unwrap());
            if params
                .get("max_count")
                .is_some_and(|limit| limit.parse::<u32>().unwrap() == count)
            {
                return reply("text/plain", count.to_string());
            }
            let target = &params["location"];
            let code = &params["redirect_status"];
            let original = query.split("&count=").next().unwrap();
            let location = format!("{target}?{original}&count={}", count + 1);
            (
                format!("{code} Redirect"),
                format!("text/plain\r\nLocation: {location}"),
                vec![],
            )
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

fn stream_resource(path: &str, conn: &mut TcpStream) -> bool {
    let (file, query) = path.split_once('?').unwrap_or((path, ""));
    let malformed = match file {
        "/fetch/api/resources/trickle.py" => false,
        "/fetch/api/resources/bad-chunk-encoding.py" => true,
        _ => return false,
    };
    let params =
        url::form_urlencoded::parse(query.as_bytes()).collect::<std::collections::HashMap<_, _>>();
    let count = params
        .get("count")
        .map_or(50, |s| s.parse::<usize>().unwrap());
    let delay = Duration::from_millis(
        params
            .get("ms")
            .map_or(if malformed { 1000 } else { 500 }, |s| s.parse().unwrap()),
    );
    let header = if malformed {
        "Transfer-Encoding: chunked\r\n"
    } else if params.contains_key("notype") {
        ""
    } else {
        "Content-Type: text/plain\r\n"
    };
    thread::sleep(delay);
    if write!(conn, "HTTP/1.1 200 OK\r\nConnection: close\r\n{header}\r\n").is_err() {
        return true;
    }
    thread::sleep(delay);
    let chunk = if malformed {
        "a\r\nTEST_CHUNK\r\n"
    } else {
        "TEST_TRICKLE\n"
    };
    for _ in 0..count {
        if conn.write_all(chunk.as_bytes()).is_err() {
            return true;
        }
        thread::sleep(delay);
    }
    if malformed {
        let _ = conn.write_all(b"garbage");
    }
    true
}

pub(super) fn fixture_page(path: &str) -> String {
    let file = std::path::Path::new("script/tests/upstream/fetch/api").join(path);
    let source = fs::read_to_string(&file).unwrap();
    let mut page = format!(
        r#"<!doctype html><body><script src="/harness.js"></script><script>{REPORT}</script>"#
    );
    for helper in source
        .lines()
        .filter_map(|s| s.strip_prefix("// META: script="))
    {
        let helper = if let Some(h) = helper.strip_prefix('/') {
            std::path::Path::new("script/tests/upstream").join(h)
        } else {
            file.parent().unwrap().join(helper)
        };
        let js = fs::read_to_string(helper).unwrap();
        page += &format!("<script>{js}</script>");
    }
    page += &format!("<script>{source}</script>");
    page
}

fn fixture(path: &str, count: usize) {
    let page = fixture_page(path);
    let (title, requests) = serve_with_streams(
        &format!("/fetch/api/{path}.html"),
        move |url, method, headers, body| {
            if url.ends_with(".html") {
                reply("text/html", page.clone())
            } else {
                resource(url, method, headers, body)
            }
        },
        stream_resource,
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&title)
            .unwrap_or_else(|_| panic!("{path} {title} {requests:?}")),
        json!({"status":0,"count":count,"failures":[]}),
        "{path} {requests:?}"
    );
}
#[test]
fn upstream_stream_response() {
    fixture("basic/stream-response.any.js", 2);
}
#[test]
fn upstream_error_after_headers() {
    fixture("basic/error-after-response.any.js", 2);
}
#[test]
fn upstream_stream_creation() {
    fixture("basic/stream-safe-creation.any.js", 63);
}
#[test]
fn upstream_abort_request() {
    fixture("abort/request.any.js", 18);
}
#[test]
fn upstream_upload() {
    fixture("basic/request-upload.any.js", 18);
}
#[test]
fn upstream_request_headers() {
    fixture("basic/request-headers.any.js", 25);
}
#[test]
fn upstream_redirect_method() {
    fixture("redirect/redirect-method.any.js", 15);
}
#[test]
fn upstream_redirect_count() {
    fixture("redirect/redirect-count.any.js", 10);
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
    let (title, requests) = serve_raw("/index.html", |path, method, headers, _| {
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

#[test]
fn multipart_snapshots_clone_and_redirect_308() {
    let (title, paths) = serve_raw("/send?stage=1", |path, method, headers, body| match path {
        "/send?stage=1" => reply(
            "text/html",
            r#"<!doctype html><base href="/action/"><body><script>
            async function run(){
                if(location!==document.location || location.search!=="?stage=1" ||
                   String(location)!==location.origin+"/send?stage=1")throw new Error("location");
                const raw=new Uint8Array([99,0,255,65,99]);
                const form=new FormData();
                form.append("title","눈\n비");
                form.append("asset",new Blob([raw.subarray(1,4)]),"image.bin");
                const request=new Request("send#hidden",{method:"POST",body:form});
                form.set("title","changed");
                raw.fill(0);
                const copy=request.clone();
                const saved=request.body;
                const pending=fetch(request);
                if(!request.bodyUsed||!saved.locked||copy.bodyUsed)throw new Error("body transfer");
                const response=await pending;
                if(!response.redirected || !response.url.endsWith("/done"))throw new Error("redirect");
                const a=await response.bytes(),b=await copy.bytes();
                if(a.length!==b.length||!a.every((v,i)=>v===b[i]))throw new Error("replay");
                try {await fetch(request)}catch(e){if(e instanceof TypeError)return "ok"}
                throw new Error("reused body");
            }
            run().then(v=>document.title=v,e=>document.title=String(e));
            </script>"#,
        ),
        "/action/send" | "/done" => {
            assert_eq!(method, "POST");
            let boundary = header(headers, "content-type")
                .unwrap()
                .strip_prefix("multipart/form-data; boundary=")
                .unwrap();
            let mut expected=format!("--{boundary}\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\n눈\r\n비\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"asset\"; filename=\"image.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes();
            expected.extend_from_slice(&[0, 255, 65]);
            expected.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
            assert_eq!(body, expected);
            if path == "/action/send" {
                (
                    "308 Permanent Redirect".into(),
                    "text/plain\r\nLocation: /done".into(),
                    vec![],
                )
            } else {
                reply("application/octet-stream", body)
            }
        }
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(title, "ok", "{paths:?}");
    assert_eq!(paths, ["/send?stage=1", "/action/send", "/done"]);
}

#[test]
fn upload_quota_abort_and_stream_refusal() {
    let (title, paths) = serve_raw("/", |path, method, _, bytes| match path {
        "/" => reply(
            "text/html",
            r#"<!doctype html><body><script>
        async function run(){
            const send=(url,body,init={})=>fetch(url,{method:"POST",body,keepalive:true,...init});
            const reject=async pending=>{
                try{await pending}catch(e){if(e instanceof TypeError)return}
                throw new Error("expected TypeError");
            };
            const c=new AbortController();
            const aborted=send("/cancel",new Uint8Array(65536),{signal:c.signal});
            c.abort("cancelled");
            if(await aborted.catch(e=>e)!=="cancelled") throw new Error("abort");
            const first=send("/exact",new Uint8Array(65536));
            await reject(send("/over","a"));
            const response=await first;
            await reject(send("/during-body","a"));
            if(await response.text()!=="ok") throw new Error("incomplete response");
            await reject(send("/oversized",new Uint8Array(65537)));
            await reject(send("/stream",new ReadableStream({start(c){c.close()}}),{duplex:"half",keepalive:false}));
            const result=await send("/reuse","한글");
            return result.text();
        }
        run().then(v=>document.title=v,e=>document.title=String(e));
        </script>"#,
        ),
        "/exact" => {
            assert_eq!(method, "POST");
            assert_eq!(bytes, vec![0; 65536]);
            reply("text/plain", "ok")
        }
        "/reuse" => {
            assert_eq!(bytes, "한글".as_bytes());
            reply("text/plain", "released")
        }
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(title, "released", "{paths:?}");
    assert_eq!(paths, ["/", "/exact", "/reuse"]);
}

// The server cannot send the next bytes until it receives an acknowledgement
// from the page. This checks actual incremental delivery without timing races.
#[test]
fn incremental_headers_and_byob_drive_the_server() {
    use std::sync::Mutex;
    let held = Mutex::new(None::<TcpStream>);
    let (title, paths) = serve_with_streams(
        "/",
        |path, method, _, _| {
            if path == "/" {
                return reply(
                    "text/html",
                    r#"<!doctype html><body><script>
            async function run(){
                const r=await fetch("/parts");
                if(r.headers.get("x-stage")!=="ready")throw new Error("headers");
                const clone=r.clone();
                const reader=r.body.getReader({mode:"byob"});
                await fetch("/headers-ok",{method:"HEAD"});
                const first=await reader.read(new Uint8Array(8));
                if(first.done||first.value.join()!=="65,226")throw new Error("first");
                await fetch("/read-ok",{method:"HEAD"});
                const second=await reader.read(new Uint8Array(8),{min:3});
                if(second.done||second.value.join()!=="130,172,66")throw new Error("second");
                const end=await reader.read(new Uint8Array(1));
                await reader.closed;
                if(!end.done||end.value.length!==0)throw new Error("EOF");
                return clone.text();
            }
            run().then(v=>document.title=v,e=>document.title=String(e));
            </script>"#,
                );
            }
            assert_eq!(method, "HEAD");
            reply("text/plain", "")
        },
        move |path, conn| {
            let mut slot = held.lock().unwrap();
            match path {
                "/parts" => {
                    write!(conn,"HTTP/1.1 200 OK\r\nX-Stage: ready\r\nContent-Length: 5\r\nConnection: close\r\n\r\n").unwrap();
                    *slot = Some(conn.try_clone().unwrap());
                    true
                }
                "/headers-ok" => {
                    slot.as_mut().unwrap().write_all(&[65, 226]).unwrap();
                    false
                }
                "/read-ok" => {
                    slot.take().unwrap().write_all(&[130, 172, 66]).unwrap();
                    false
                }
                "/" => false,
                _ => panic!("unexpected request {path}"),
            }
        },
    );
    assert_eq!(title, "A€B", "{paths:?}");
    assert_eq!(paths, ["/", "/parts", "/headers-ok", "/read-ok"]);
}

#[test]
fn cancel_and_abort_after_headers() {
    use std::sync::Mutex;
    let held = Mutex::new(Vec::new());
    let (title, paths) = serve_with_streams(
        "/",
        |path, _, _, _| {
            assert_eq!(path, "/");
            reply(
                "text/html",
                r#"<!doctype html><body><script>
        async function run(){
            const c=new AbortController(), token={};
            const r=await fetch("/wait",{signal:c.signal});
            const copy=r.clone();
            const rd=r.body.getReader();
            const first=await rd.read();
            if(first.value[0]!==65)throw new Error("wrong byte");
            const pending=rd.read();
            const text=copy.text();
            c.abort(token);
            for(const p of [pending,rd.closed,text]){
                if(await p.catch(e=>e)!==token) throw new Error("lost reason");
            }
            const d=new AbortController();
            const response=await fetch("/unread",{signal:d.signal});
            d.abort();
            for(let i=0;i<2;i++){
                const e=await response.json().catch(err=>err);
                if(e.name!=="AbortError")throw new Error("abort "+e);
            }
            const last=await fetch("/cancel");
            await last.body.cancel();
            return last.bodyUsed?"cancelled":"not disturbed";
        }
        run().then(v=>document.title=v,e=>document.title=String(e));
        </script>"#,
            )
        },
        move |path, conn| {
            if path == "/" {
                return false;
            }
            write!(
                conn,
                "HTTP/1.1 200 OK\r\nContent-Length: 50\r\nConnection: close\r\n\r\nA"
            )
            .unwrap();
            // No EOF. The document must finish on cancellation alone.
            held.lock().unwrap().push(conn.try_clone().unwrap());
            true
        },
    );
    assert_eq!(title, "cancelled", "{paths:?}");
    assert_eq!(paths, ["/", "/wait", "/unread", "/cancel"]);
}

#[test]
fn decoded_body_limit_and_truncated_download() {
    let (title, paths) = serve_with_streams(
        "/",
        |path, _, _, _| match path {
            "/" => reply(
                "text/html",
                r#"<!doctype html><script>
        async function run(){
            const results=[];
            for(const url of ["/short","/exact","/over"]){
                try {
                    const response=await fetch(url);
                    results.push(response.status);
                    const bytes=await response.bytes();
                    results.push(bytes.length,bytes.at(-1));
                } catch (err){results.push(err.name)}
            }
            document.title=results.join(",");
        }
        run();
        </script>"#,
            ),
            "/exact" => reply("application/octet-stream", vec![120; 4_000_000]),
            "/over" => reply("application/octet-stream", vec![120; 4_000_001]),
            _ => panic!("unexpected request {path}"),
        },
        |path, conn| {
            if path != "/short" {
                return false;
            }
            write!(
                conn,
                "HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\nshort"
            )
            .unwrap();
            true
        },
    );
    assert_eq!(
        title, "200,TypeError,200,4000000,120,200,TypeError",
        "{paths:?}"
    );
}

#[test]
fn form_data_from_controls_to_multipart() {
    let (title, paths) = serve_raw("/form", |path, method, headers, body| match path {
        "/form" => reply(
            "text/html",
            r#"<!doctype html><form>
        <input type="hidden" name="id" value="9">
        <select multiple name="ink"><option selected>red<option disabled selected>blue<option selected>green</select>
        <button name="save" value="yes"></button>
        </form><script>
        const form=document.querySelector("form");
        form.onformdata=e=>e.formData.append("note","눈\n비");
        const data=new FormData(form,form.querySelector("button"));
        const request=new Request("/send",{method:"POST",body:data});
        data.delete("ink");
        fetch(request).then(r=>r.text()).then(t=>document.title=t);
        </script>"#,
        ),
        "/send" => {
            assert_eq!(method, "POST");
            let boundary = header(headers, "content-type")
                .unwrap()
                .strip_prefix("multipart/form-data; boundary=")
                .unwrap();
            let mut expected = String::new();
            for (name, value) in [
                ("id", "9"),
                ("ink", "red"),
                ("ink", "green"),
                ("save", "yes"),
                ("note", "눈\r\n비"),
            ] {
                expected.push_str(&format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"));
            }
            expected.push_str(&format!("--{boundary}--\r\n"));
            assert_eq!(body, expected.as_bytes());
            reply("text/plain", "received")
        }
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(title, "received");
    assert_eq!(paths, ["/form", "/send"]);
}

#[test]
fn navigator_user_agent_matches_document_and_fetch_headers() {
    let expected = concat!(
        "ChromiumRust/",
        env!("CARGO_PKG_VERSION"),
        " (Linux; Blitz)"
    );
    let (title, requests) = serve_raw("/agent.html", move |path, method, headers, _| {
        assert_eq!(method, "GET");
        let ua = header(headers, "user-agent").unwrap();
        assert_eq!(ua, expected);
        match path {
            "/agent.html" => reply(
                "text/html",
                r#"<!doctype html><body><script>
                const original=navigator.userAgent;
                navigator.userAgent="modified";
                fetch("/echo").then(r=>r.text()).then(value=>{
                  document.title=[original,navigator.userAgent===original,value===original].join("|");
                });
            </script>"#,
            ),
            "/echo" => reply("text/plain", ua.to_owned()),
            _ => panic!("unexpected request {path}"),
        }
    });
    assert_eq!(title, format!("{expected}|true|true"), "{requests:?}");
}
