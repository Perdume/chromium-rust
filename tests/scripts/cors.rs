// Real HTTP origins. Substitute the WPT server variables, leave the JS
// assertions intact, and implement the used subset of the pinned preflight.py.
use super::{
    events::HARNESS,
    modules::serve_listeners,
    network_fetch::{fixture_page, header},
};
use serde_json::json;
use std::{collections::HashMap, net::TcpListener, sync::Mutex};

pub(super) fn tls_config() -> std::sync::Arc<rustls::ServerConfig> {
    use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer, pem::PemObject};
    let cert = CertificateDer::from_pem_slice(include_bytes!("tls/localhost.pem")).unwrap();
    // PKCS#8 wrapper and a public test-only Ed25519 seed (32 zero bytes).
    let mut key = vec![
        0x30, 0x2e, 2, 1, 0, 0x30, 5, 6, 3, 0x2b, 0x65, 0x70, 4, 0x22, 4, 0x20,
    ];
    key.resize(48, 0);
    rustls::ServerConfig::builder_with_provider(rustls_rustcrypto::provider().into())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], PrivatePkcs8KeyDer::from(key).into())
        .unwrap()
        .into()
}

fn run(page: String) -> (String, Vec<String>) {
    run_at("/fetch/api/cors/test.html", page)
}
fn run_at(document: &'static str, page: String) -> (String, Vec<String>) {
    let listeners: Vec<_> = (0..3)
        .map(|_| TcpListener::bind("127.0.0.1:0").unwrap())
        .collect();
    let ports: Vec<_> = listeners
        .iter()
        .map(|l| l.local_addr().unwrap().port().to_string())
        .collect();
    let page = page
        .replace("{{host}}", "localhost")
        .replace("{{ports[http][0]}}", &ports[0])
        .replace("{{ports[http][1]}}", &ports[1])
        .replace("{{ports[https][0]}}", &ports[2]);
    let origin = format!("http://localhost:{}", ports[0]);
    let preflights = Mutex::new(HashMap::new());
    let counts = Mutex::new(HashMap::<String, u32>::new());
    serve_listeners(
        document,
        "localhost",
        listeners,
        Some((ports[2].parse().unwrap(), tls_config())),
        move |path, method, h, body| {
            let (file, query) = path.split_once('?').unwrap_or((path, ""));
            let mut status = "200 OK".to_string();
            let mut mime = "text/plain".to_owned();
            let mut data = vec![];
            let params = url::form_urlencoded::parse(query.as_bytes()).collect::<HashMap<_, _>>();
            let token = params
                .get("token")
                .map(|s| s.to_string())
                .unwrap_or_default();
            match file {
                name if name == document => {
                    mime = "text/html\r\nSet-Cookie: private=1; Path=/".into();
                    data = page.clone().into_bytes();
                }
                "/fetch/cross-origin-resource-policy/resources/hello.py" => {
                    mime += &format!("\r\nCross-Origin-Resource-Policy: {}", params["corp"]);
                    if let Some(requester) = header(h, "origin") {
                        assert_eq!(requester, origin);
                        mime += &format!("\r\nAccess-Control-Allow-Origin: {requester}");
                    }
                    data = b"hello".to_vec();
                }
                "/fetch/cross-origin-resource-policy/resources/redirect.py" => {
                    status = "302 Found".into();
                    mime += &format!("\r\nLocation: {}", params["redirectTo"]);
                    if let Some(corp) = params.get("corp") {
                        mime += &format!("\r\nCross-Origin-Resource-Policy: {corp}");
                    }
                }
                "/opaque-upload" => {
                    assert_eq!(method, "POST");
                    assert_eq!(header(h, "origin"), Some(origin.as_str()));
                    assert_eq!(header(h, "content-type"), Some("text/plain"));
                    assert!(header(h, "authorization").is_none());
                    assert!(header(h, "x-private").is_none());
                    assert!(header(h, "cookie").is_none());
                    assert_eq!(body, b"payload");
                    status = "404 Not Found".into();
                    mime += "\r\nAccess-Control-Allow-Origin: *\r\nX-Private: hidden";
                    data = b"classified".to_vec();
                }
                "/fetch/api/resources/inspect-headers.py" => {
                    if params.contains_key("cors") {
                        mime += &format!(
                            "\r\nAccess-Control-Allow-Origin: {}\r\nAccess-Control-Expose-Headers: x-request-referer",
                            header(h, "origin").unwrap_or("*")
                        );
                    }
                    if let Some(value) = header(h, "referer") {
                        mime += &format!("\r\nX-Request-Referer: {value}");
                    }
                }
                "/fetch/api/resources/redirect.py" => {
                    if let Some(policy) = params.get("redirect_referrerpolicy") {
                        mime += &format!("\r\nReferrer-Policy: {policy}");
                    }
                    let requester = header(h, "origin");
                    if let Some(value) = requester {
                        assert_eq!(value, origin);
                        mime += "\r\nAccess-Control-Allow-Credentials: true";
                    }
                    mime += &format!(
                        "\r\nAccess-Control-Allow-Origin: {}",
                        requester.unwrap_or("*")
                    );
                    if method == "OPTIONS" {
                        assert!(header(h, "access-control-request-method").is_some());
                        if let Some(names) = params.get("allow_headers") {
                            mime += &format!("\r\nAccess-Control-Allow-Headers: {names}");
                        }
                        if !params.contains_key("redirect_preflight") {
                            return (status, mime, data);
                        }
                    }
                    let mut location = params["location"].to_string();
                    if !params.contains_key("simple") {
                        location.push(if location.contains('?') { '&' } else { '?' });
                        location += query;
                        location += "&count=1";
                    }
                    status = format!(
                        "{} Redirect",
                        params.get("redirect_status").map_or("302", |s| s.as_ref())
                    );
                    mime += &format!("\r\nLocation: {location}");
                }
                "/transfer" => {
                    assert_eq!(method, "PUT");
                    assert_eq!(header(h, "authorization"), Some("test-only"));
                    assert_eq!(body, b"payload");
                    status = "307 Temporary Redirect".into();
                    mime += &format!(
                        "\r\nLocation: https://localhost:{}/receive?{query}",
                        ports[2]
                    );
                }
                "/receive" => {
                    assert_eq!(header(h, "origin"), Some(origin.as_str()));
                    assert!(header(h, "authorization").is_none());
                    mime += &format!("\r\nAccess-Control-Allow-Origin: {origin}");
                    if method == "OPTIONS" {
                        assert!(body.is_empty());
                        assert_eq!(header(h, "access-control-request-method"), Some("PUT"));
                        assert_eq!(header(h, "access-control-request-headers"), Some("x-tag"));
                        if query == "allow" {
                            mime += "\r\nAccess-Control-Allow-Methods: PUT\r\nAccess-Control-Allow-Headers: x-tag";
                        }
                    } else {
                        assert_eq!(query, "allow");
                        assert_eq!(method, "PUT");
                        assert_eq!(header(h, "x-tag"), Some("public"));
                        data = body.to_vec();
                    }
                }
                "/grant" => {
                    let requester = header(h, "origin").unwrap();
                    assert!(requester == origin || requester == "null");
                    mime += &format!("\r\nAccess-Control-Allow-Origin: {requester}");
                    let mut counts = counts.lock().unwrap();
                    let n = counts.entry(requester.to_string()).or_default();
                    if method == "OPTIONS" {
                        *n += 1;
                        mime += "\r\nAccess-Control-Max-Age: 3600\r\nAccess-Control-Allow-Headers: x-test";
                    } else {
                        assert_eq!(header(h, "x-test"), Some("one"));
                        data = format!("{requester}/{n}").into_bytes();
                    }
                }
                "/harness.js" => {
                    mime = "text/javascript".into();
                    data = HARNESS.into();
                }
                "/fetch/api/resources/clean-stash.py" => {
                    preflights.lock().unwrap().remove(&token);
                }
                _ => {
                    let requester = header(h, "origin").unwrap_or("");
                    if file == "/fetch/api/resources/preflight.py" && requester == "null" {
                        assert!(
                            params.contains_key("count"),
                            "unexpected tainted origin {path}"
                        );
                    } else if file != "/fetch/api/resources/top.txt"
                        || header(h, "origin").is_some()
                    {
                        assert_eq!(header(h, "origin"), Some(origin.as_str()), "{path}");
                    }
                    assert!(header(h, "cookie").is_none());
                    match file {
                        "/fetch/api/resources/top.txt" => {
                            data = b"top".to_vec();
                            let pipe = params.get("pipe").map_or("", |s| s.as_ref());
                            for command in pipe.split("header(").skip(1) {
                                let (name, value) =
                                    command.split_once(')').unwrap().0.split_once(',').unwrap();
                                let value = value.trim().replace("\\,", ",");
                                match name {
                                    "Content-Type" => mime = value,
                                    "Content-Length" => assert_eq!(value, "3"),
                                    _ => mime += &format!("\r\n{name}: {value}"),
                                }
                            }
                        }
                        "/fetch/api/resources/preflight.py" => {
                            for value in
                                params.get("origin").map_or("*", |s| s.as_ref()).split(", ")
                            {
                                mime += &format!("\r\nAccess-Control-Allow-Origin: {value}");
                            }
                            if params.contains_key("clear-stash") {
                                let cleared = preflights.lock().unwrap().remove(&token).is_some();
                                return (
                                    status,
                                    mime,
                                    if cleared {
                                        b"1".to_vec()
                                    } else {
                                        b"0".to_vec()
                                    },
                                );
                            }
                            if params.contains_key("credentials") {
                                mime += "\r\nAccess-Control-Allow-Credentials: true";
                            }
                            if method == "OPTIONS" {
                                assert_eq!(header(h, "accept"), Some("*/*"));
                                assert!(header(h, "access-control-request-method").is_some());
                                assert!(header(h, "authorization").is_none());
                                assert!(header(h, "x-force-preflight").is_none());
                                for (key, name) in [
                                    ("allow_methods", "Allow-Methods"),
                                    ("allow_headers", "Allow-Headers"),
                                    ("max_age", "Max-Age"),
                                ] {
                                    if let Some(value) = params.get(key) {
                                        mime += &format!("\r\nAccess-Control-{name}: {value}");
                                    }
                                }
                                if let Some(code) = params.get("preflight_status") {
                                    status = format!("{code} Status");
                                }
                                let requested =
                                    header(h, "access-control-request-headers").map(str::to_owned);
                                let agent = header(h, "user-agent").unwrap().to_owned();
                                preflights.lock().unwrap().insert(
                                    token,
                                    (
                                        requested,
                                        agent,
                                        header(h, "referer").unwrap_or_default().to_owned(),
                                    ),
                                );
                            } else {
                                let stash = preflights.lock().unwrap();
                                let did = u8::from(stash.contains_key(&token));
                                if params.contains_key("checkUserAgentHeaderInPreflight") {
                                    assert_eq!(
                                        header(h, "user-agent"),
                                        Some(stash[&token].1.as_str())
                                    );
                                }
                                let referer = header(h, "referer").unwrap_or_default();
                                let preflight = stash.get(&token).map_or("", |v| v.2.as_str());
                                mime += &format!(
                                    "\r\nX-Referrer: {referer}\r\nX-Preflight-Referrer: {preflight}"
                                );
                                if !params.contains_key("control_request_headers") {
                                    mime += "\r\nX-Control-Request-Headers: ";
                                } else if let Some((Some(names), _, _)) = stash.get(&token) {
                                    mime += &format!("\r\nX-Control-Request-Headers: {names}");
                                }
                                mime += &format!(
                                    "\r\nAccess-Control-Expose-Headers: x-did-preflight, x-origin, x-referrer, x-preflight-referrer, x-control-request-headers\r\nx-origin: {requester}\r\nx-did-preflight: {did}"
                                );
                            }
                        }
                        "/cache" => {
                            let mut counts = counts.lock().unwrap();
                            let count = counts.entry(path.to_string()).or_default();
                            if method == "OPTIONS" {
                                *count += 1;
                                let age = if query == "zero" { "0" } else { "3600" };
                                mime += &format!(
                                    "\r\nAccess-Control-Max-Age: {age}\r\nAccess-Control-Allow-Headers: X-A, X-B\r\nAccess-Control-Allow-Methods: PUT, PATCH"
                                );
                            } else {
                                data = count.to_string().into_bytes();
                            }
                            // An OPTIONS permission must never authorize reading a
                            // subsequent response that lacks its own allow-origin.
                            if header(h, "x-a") != Some("revoke") {
                                mime += &format!(
                                    "\r\nAccess-Control-Allow-Origin: {origin}\r\nAccess-Control-Allow-Credentials: true"
                                );
                            }
                        }
                        "/deny" | "/allow" => {
                            mime += "\r\nAccess-Control-Allow-Origin: *";
                            if method == "OPTIONS" {
                                assert_eq!(header(h, "access-control-request-method"), Some("PUT"));
                                assert_eq!(
                                    header(h, "access-control-request-headers"),
                                    Some("content-type,x-a,x-z")
                                );
                                assert!(body.is_empty() && header(h, "x-a").is_none());
                                if file == "/allow" {
                                    mime += "\r\nAccess-Control-Allow-Methods: PUT\r\nAccess-Control-Allow-Headers: X-Z, Content-Type, X-A";
                                }
                            } else {
                                assert_eq!(
                                    (method, file, body),
                                    ("PUT", "/allow", b"{}".as_slice())
                                );
                                data = b"reply".to_vec();
                            }
                        }
                        "/wild" => {
                            mime += "\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Credentials: true"
                        }
                        "/missing" => data = b"secret".to_vec(),
                        "/go" => {
                            status = "302 Found".into();
                            mime += "\r\nLocation: /allow";
                        }
                        _ => panic!("unexpected request {path}"),
                    }
                }
            }
            (status, mime, data)
        },
        |_, _| false,
    )
}

#[test]
fn checks_before_upload_and_response() {
    let (title,requests)=run(r#"<!doctype html><body><script>
    async function run(){
        const base="http://localhost:{{ports[http][1]}}";
        const init={method:"PUT",headers:{"X-Z":"z","X-A":"a","Content-Type":"application/json"},body:"{}"};
        for(const [path,options] of [["/deny",init],["/unreachable",{mode:"same-origin"}],["/missing",{}],["/wild",{credentials:"include"}],["/go",{}]]){
            let error=await fetch(base+path,options).catch(e=>e);
            if(!(error instanceof TypeError))throw new Error(path);
        }
        const r=await fetch(base+"/allow",init),copy=r.clone();
        if(copy.type!=="cors"||await r.text()!=="reply"||await copy.text()!=="reply")throw new Error("clone");
        return "passed";
    }
    run().then(v=>document.title=v,e=>document.title=String(e));
    </script>"#.into());
    assert_eq!(title, "passed", "{requests:?}");
    assert_eq!(
        &requests[1..],
        ["/deny", "/missing", "/wild", "/go", "/allow", "/allow"]
    );
}

fn fixture(name: &str, count: usize) {
    fixture_requests(name, count);
}
fn fixture_requests(name: &str, count: usize) -> Vec<String> {
    let (title, requests) = run(fixture_page(&format!("cors/cors-{name}.js")));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&title)
            .unwrap_or_else(|_| panic!("{name} {title} {requests:?}")),
        json!({"status":0,"count":count,"failures":[]}),
        "{name} {} requests",
        requests.len()
    );
    requests
}
#[test]
fn filtering() {
    fixture("filtering.sub.any", 19)
}
#[test]
fn expose_star() {
    fixture("expose-star.sub.any", 3)
}
#[test]
fn multiple_origins() {
    fixture("multiple-origins.sub.any", 6)
}
#[test]
fn preflight_status() {
    fixture("preflight-status.any", 27)
}
#[test]
fn response_validation() {
    fixture("preflight-response-validation.any", 2)
}
#[test]
fn preflight_star() {
    fixture("preflight-star.any", 34)
}
#[test]
fn preflight_cache() {
    fixture("preflight-cache.any", 2)
}
#[test]
fn preflight_methods_and_headers() {
    fixture("preflight.any", 22)
}

#[test]
fn cached_preflight_does_not_cache_responses() {
    let (title,requests)=run(r##"<!doctype html><body><script>
    async function run(){
        const url="http://localhost:{{ports[http][1]}}/cache";
        async function check(expected,options={},tail=""){
            const r=await fetch(url+tail,{method:"PUT",headers:{"X-A":"one"},...options});
            const seen=await r.text();
            if(seen!==String(expected))throw new Error(tail+JSON.stringify(options)+": "+seen+" expected "+expected);
        }
        await check(1);
        await check(1,{method:"PATCH",headers:{"X-B":"two"}},"#fragment");
        await check(2,{credentials:"include"});
        await check(2,{cache:"force-cache"});
        await check(3,{cache:"no-cache"});
        await check(4,{cache:"reload"});
        await check(4);
        await check(1,{cache:"no-store"},"?fresh");
        await check(2,{},"?fresh");
        await check(2,{},"?fresh");
        await check(1,{},"?zero");
        await check(2,{},"?zero");
        const denied=await fetch(url,{method:"PUT",headers:{"X-A":"revoke"}}).catch(e=>e);
        if(!(denied instanceof TypeError))throw new Error("exposed cached response");
        return "passed";
    }
    run().then(v=>document.title=v,e=>document.title=String(e));
    </script>"##.into());
    assert_eq!(title, "passed", "{requests:?}");
    assert_eq!(requests.len(), 1 + 13 + 8);
}

#[test]
fn basic() {
    fixture("basic.any", 15)
}
#[test]
fn no_preflight() {
    fixture("no-preflight.any", 15)
}

#[test]
fn no_cors_mode() {
    let (title, requests) = run(fixture_page("basic/mode-no-cors.sub.any.js"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&title).unwrap(),
        json!({"status":0,"count":4,"failures":[]}),
        "{requests:?}"
    );
}
#[test]
fn cross_origin_resource_policy() {
    for (name, count) in [("fetch", 12), ("syntax", 7), ("scheme-restriction", 1)] {
        let (title, requests) = run_at(
            "/fetch/cross-origin-resource-policy/test.html",
            fixture_page(&format!("../cross-origin-resource-policy/{name}.any.js")),
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&title).unwrap(),
            json!({"status":0,"count":count,"failures":[]}),
            "{name} {requests:?}"
        );
    }
}

// This run uses the ordinary trust store, with no injected test root.
// Require a TLS alert on the wire, not just a rejected JS promise.
#[test]
fn untrusted_tls_fails_even_for_opaque_responses() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let server = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut socket = loop {
            if let Ok((socket, _)) = listener.accept() {
                break socket;
            }
            assert!(
                Instant::now() < deadline,
                "TLS connection was never attempted"
            );
            thread::sleep(Duration::from_millis(2));
        };
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut tls = rustls::ServerConnection::new(tls_config()).unwrap();
        let err = tls.complete_io(&mut socket).unwrap_err();
        assert!(
            matches!(
                err.get_ref()
                    .and_then(|e| e.downcast_ref::<rustls::Error>()),
                Some(rustls::Error::AlertReceived(
                    rustls::AlertDescription::UnknownCA
                ))
            ),
            "{err:?}"
        );
    });
    let (title, _) = super::modules::serve_raw("/", move |_, _, _, _| {
        let page = format!(
            r#"<!doctype html><body><script>
        fetch("https://{addr}/private",{{mode:"no-cors"}})
          .then(()=>document.title="exposed",e=>document.title=e.name);
        </script>"#
        );
        ("200 OK".into(), "text/html".into(), page.into_bytes())
    });
    server.join().unwrap();
    assert_eq!(title, "TypeError");
}

#[test]
fn opaque_redirect_chain_stays_filtered() {
    let (title, requests) = run(r#"<!doctype html><body><script>
    async function test(){
      const dir="/fetch/cross-origin-resource-policy/resources/";
      const initial="http://127.0.0.1:{{ports[http][0]}}"+dir+"redirect.py?redirectTo=";
      const final=location.origin+dir+"hello.py?corp=same-origin";
      const url=initial+encodeURIComponent(final);
      for(const redirect of ["manual","error"]){
        const e=await fetch(url,{mode:"no-cors",redirect}).catch(e=>e);
        if(!(e instanceof TypeError))throw Error(redirect);
      }
      const response=await fetch(url,{mode:"no-cors"});
      for(const r of [response,response.clone()]){
        if(r.ok||r.status!==0||r.statusText||r.url||r.type!=="opaque"||r.redirected||
           r.body!==null||r.bodyUsed||[...r.headers].length||await r.text()!==""||
           (await r.arrayBuffer()).byteLength||r.bodyUsed)throw Error("opaque response");
        let immutable=false;
        try{r.headers.set("secret","hello")}catch(e){immutable=e instanceof TypeError}
        if(!immutable)throw Error("mutable");
      }
      return "passed";
    }
    test().then(v=>document.title=v,e=>document.title=String(e));
    </script>"#
        .into());
    assert_eq!(title, "passed", "{requests:?}");
    assert_eq!(requests.len(), 3);
    assert!(requests[1].contains("redirect.py?"));
    assert!(requests[2].ends_with("hello.py?corp=same-origin"));
}

#[test]
fn opaque_post_restricts_author_headers_before_tls() {
    let (title, paths) = run(r#"<!doctype html><body><script>
    async function test(){
       const resp=await fetch("https://localhost:{{ports[https][0]}}/opaque-upload",{
         mode:"no-cors",method:"POST",body:"payload",
         headers:{"Content-Type":"text/plain","Authorization":"ignored","X-Private":"ignored"}
       });
       if(resp.status!==0||resp.type!=="opaque"||resp.url||[...resp.headers].length||
           await resp.text()!==""||resp.body!==null)throw Error("leak");
       return "passed";
    }
    test().then(v=>document.title=v,e=>document.title=String(e));
    </script>"#
        .into());
    assert_eq!(title, "passed");
    assert_eq!(&paths[1..], ["/opaque-upload"]);
}

#[test]
fn redirect_origins() {
    assert_eq!(fixture_requests("redirect.any", 20).len(), 62);
}
#[test]
fn origin_matching() {
    // Page and harness, 17 cleanups, 15 simple requests, two OPTIONS,
    // and only the PUT whose preflight succeeded.
    assert_eq!(fixture_requests("origin.any", 17).len(), 37);
}
#[test]
fn redirect_credentials() {
    // All 65 initial URLs must be reached, including the last rejection.
    let paths = fixture_requests("redirect-credentials.any", 65);
    assert_eq!(
        paths
            .iter()
            .filter(|s| s.starts_with("/fetch/api/resources/redirect.py?"))
            .count(),
        65
    );
    assert_eq!(paths.len(), 72);
}
#[test]
fn redirect_then_preflight() {
    assert_eq!(fixture_requests("redirect-preflight.any", 30).len(), 107);
}
#[test]
fn preflight_then_redirect() {
    assert_eq!(fixture_requests("preflight-redirect.any", 10).len(), 37);
}
#[test]
fn tainted_cache() {
    assert_eq!(fixture_requests("preflight-cache-tainted.any", 2).len(), 20);
}

#[test]
fn redirected_put_removes_authorization_before_preflight() {
    let (title,requests)=run(r#"<!doctype html><body><script>
    async function test(){
      const init={method:"PUT",body:"payload",headers:{Authorization:"test-only","X-Tag":"public"}};
      for (const [url,options] of [["/transfer?blocked",init],["/transfer?allow",{...init,mode:"same-origin"}]]){
        if(!(await fetch(url,options).catch(e=>e) instanceof TypeError))throw Error(url);
      }
      const r=await fetch("/transfer?allow",init);
      if(!r.redirected||r.type!=="cors"||await r.text()!=="payload")throw Error("replay");
      return "passed";
    }
    test().then(v=>document.title=v,e=>document.title=String(e));
    </script>"#.into());
    assert_eq!(title, "passed", "{requests:?}");
    assert_eq!(
        &requests[1..],
        [
            "/transfer?blocked",
            "/receive?blocked",
            "/transfer?allow",
            "/transfer?allow",
            "/receive?allow",
            "/receive?allow"
        ]
    );
}

#[test]
fn null_origin_never_reuses_or_overwrites_grants() {
    // Keep the final URL byte-identical for direct and redirected requests.
    let (title,requests)=run(r#"<!doctype html><body><script>
    async function test(){
      const target="http://localhost:{{ports[http][1]}}/grant";
      const redirect="http://127.0.0.1:{{ports[http][0]}}/fetch/api/resources/redirect.py?simple&allow_headers=x-test&location="+encodeURIComponent(target);
      const direct=location.origin+"/1";
      for(const [url,expected] of [[target,direct],[redirect,"null/1"],[redirect,"null/2"],[target,direct]]){
        const r=await fetch(url,{headers:{"X-Test":"one"}});
        const data=await r.text();
        if(r.type!=="cors"||r.url!==target||r.redirected!==(url===redirect)||data!==expected)throw Error(data+" expected "+expected);
      }
      return "passed";
    }
    test().then(v=>document.title=v,e=>document.title=String(e));
    </script>"#.into());
    assert_eq!(title, "passed", "{requests:?}");
    assert_eq!(
        requests.iter().filter(|s| s.as_str() == "/grant").count(),
        7
    );
}

#[test]
fn preflight_referrer() {
    fixture("preflight-referrer.any", 12);
}

fn check_referrer(document: &'static str, name: &str, count: usize, total: usize) {
    let (title, requests) = run_at(document, fixture_page(&format!("{name}.any.js")));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&title)
            .unwrap_or_else(|_| panic!("{name} {title} {}", requests.len())),
        json!({"status":0,"count":count,"failures":[]}),
        "{name}"
    );
    assert_eq!(requests.len(), 2 + total);
}
#[test]
fn basic_referrer() {
    check_referrer("/fetch/api/basic/test.html", "basic/referrer", 6, 8);
    check_referrer("/fetch/api/basic/test.html", "basic/request-referrer", 2, 2);
}
#[test]
fn redirect_referrer() {
    for (name, count) in [
        ("redirect/redirect-referrer", 32),
        ("redirect/redirect-referrer-override", 128),
    ] {
        check_referrer("/fetch/api/redirect/test.html", name, count, 2 * count);
    }
}

#[test]
fn document_referrer() {
    let (title, requests) = super::modules::serve_raw("/index?a=1", |path, _, h, _| {
        if path == "/index?a=1" {
            return (
                "200 OK".into(),
                "text/html\r\nReferrer-Policy: unsafe-url, no-referrer, unknown".into(),
                br#"<!doctype html><script>
            function load(path,options){return fetch(path,options).then(r=>r.text())}
            const first=load('/first');
            </script>
            <meta name=REFERRER content=origin><meta name=referrer content=invalid>
            <template><meta name=referrer content=always></template>
            <script>const second=load('/second')</script>
            <meta name=referrer content=always>
            <script>
            Promise.all([first,second,load('/third'),load('/fourth',{referrer:''}),
            load('/fifth',{referrer:'/custom?x#secret'}),
            load('/sixth',{referrerPolicy:'no-referrer'})]).then(a=>document.title=a.join('|'))
            </script>"#
                    .to_vec(),
            );
        }
        let value = header(h, "referer")
            .map(|s| {
                let url = url::Url::parse(s).unwrap();
                url[url::Position::BeforePath..].to_owned()
            })
            .unwrap_or_default();
        ("200 OK".into(), "text/plain".into(), value.into_bytes())
    });
    assert_eq!(title, "|/|/index?a=1||/custom?x|", "{requests:?}");
    assert_eq!(requests.len(), 7);
}
