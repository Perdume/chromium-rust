// Real HTTP origins. Substitute the WPT server variables, leave the JS
// assertions intact, and implement the used subset of the pinned preflight.py.
use super::{
    events::HARNESS,
    modules::serve_listeners,
    network_fetch::{fixture_page, header},
};
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    net::TcpListener,
    sync::Mutex,
};

fn run(page: String) -> (String, Vec<String>) {
    let listeners: Vec<_> = (0..2)
        .map(|_| TcpListener::bind("127.0.0.1:0").unwrap())
        .collect();
    let ports: Vec<_> = listeners
        .iter()
        .map(|l| l.local_addr().unwrap().port().to_string())
        .collect();
    let page = page
        .replace("{{host}}", "localhost")
        .replace("{{ports[http][0]}}", &ports[0])
        .replace("{{ports[http][1]}}", &ports[1]);
    let origin = format!("http://localhost:{}", ports[0]);
    let preflights = Mutex::new(HashSet::new());
    serve_listeners(
        "/fetch/api/cors/test.html",
        "localhost",
        listeners,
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
                "/fetch/api/cors/test.html" => {
                    mime = "text/html\r\nSet-Cookie: private=1; Path=/".into();
                    data = page.clone().into_bytes();
                }
                "/harness.js" => {
                    mime = "text/javascript".into();
                    data = HARNESS.into();
                }
                "/fetch/api/resources/clean-stash.py" => {
                    preflights.lock().unwrap().remove(&token);
                }
                _ => {
                    assert_eq!(header(h, "origin"), Some(origin.as_str()), "{path}");
                    assert!(header(h, "cookie").is_none());
                    match file {
                        "/fetch/api/resources/top.txt" => {
                            data = b"top".to_vec();
                            let pipe = &params["pipe"];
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
                                preflights.lock().unwrap().insert(token);
                            } else {
                                let did = u8::from(preflights.lock().unwrap().contains(&token));
                                mime += &format!(
                                    "\r\nAccess-Control-Expose-Headers: x-did-preflight, x-origin\r\nx-origin: {origin}\r\nx-did-preflight: {did}"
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
    let (title, requests) = run(fixture_page(&format!("cors/cors-{name}.js")));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&title)
            .unwrap_or_else(|_| panic!("{name} {title} {requests:?}")),
        json!({"status":0,"count":count,"failures":[]}),
        "{name} {} requests",
        requests.len()
    );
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
