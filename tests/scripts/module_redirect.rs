use super::{
    events::{HARNESS, REPORT},
    modules::{serve_listeners, serve_raw},
    network_fetch::header,
};
use serde_json::json;
use std::{fs, net::TcpListener};

#[test]
fn upstream_import_meta() {
    for (name, count) in [
        ("import-meta-url.any.js", 3),
        ("import-meta-object.any.js", 3),
        ("import-meta-resolve.any.js", 7),
        ("import-meta-resolve-importmap.html", 4),
    ] {
        let (title, requests) = serve_raw("/import-meta/index.html", move |path, _, _, _| {
            let mut mime = "text/javascript";
            let read = |file: &str| {
                assert!(!file.contains(".."));
                fs::read_to_string(format!(
                    "script/tests/upstream/modules/module/import-meta/{file}"
                ))
                .unwrap()
            };
            let body = match path {
                "/import-meta/index.html" => {
                    mime = "text/html";
                    if name.ends_with(".html") {
                        read(name)
                    } else {
                        format!(
                            r#"<!doctype html><script src="/resources/testharness.js"></script><script src="/resources/testharnessreport.js"></script><script type="module" src="{name}"></script>"#
                        )
                    }
                }
                "/resources/testharness.js" => HARNESS.into(),
                "/resources/testharnessreport.js" => REPORT.into(),
                _ => read(path.strip_prefix("/import-meta/").unwrap()),
            };
            ("200 OK".into(), mime.into(), body.into_bytes())
        });
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&title)
                .unwrap_or_else(|_| panic!("{name} {title} {requests:?}")),
            json!({"status":0,"count":count,"failures":[]}),
            "{name} {requests:?}"
        );
    }
}

#[test]
fn use_final_base_and_keep_requested_identity() {
    let (title, requests) = serve_raw("/page", |path, method, h, _| {
        assert_eq!(method, "GET");
        let mut status = "200 OK".to_owned();
        let mut mime = "text/javascript";
        let body = match path {
            "/page" => {
                mime = "text/html";
                r#"<!doctype html>
                <script>window.runs=0</script>
                <script type=importmap>{"scopes":{"/real/":{"alias":"./real/mapped.js"}}}</script>
                <script type=module>
                const a=await import("/start#carry"),b=await import("/start#carry");
                const c=await import("/real/entry.js?q#carry"),d=await import("/other#x");
                document.title=[a===b,a===c,a.id,c.id,d.id,a.url,d.url,a.resolve,a.data,a.mapped,a.late].join("|");
                </script>"#
            }
            "/start" => {
                status = "301 Moved\r\nLocation: /temporary/x".into();
                "throw 1"
            }
            "/temporary/x" => {
                status = "302 Found\r\nLocation: ../real/entry.js?q".into();
                "throw 2"
            }
            "/other" => {
                status = "303 See Other\r\nLocation: /real/entry.js?q#replace".into();
                "throw 3"
            }
            "/real/entry.js?q" => {
                r#"import info from './data' with {type:'json'};
                export {value as mapped} from 'alias';
                export const id=++window.runs, url=import.meta.url.slice(location.origin.length);
                export const resolve=import.meta.resolve('./dynamic').slice(location.origin.length),data=info.n;
                export const late=(await import('./dynamic')).value;"#
            }
            "/real/data" => {
                assert!(header(h, "referer").unwrap().ends_with("/real/entry.js?q"));
                status = "307 Temporary Redirect\r\nLocation: /objects/answer.json".into();
                ""
            }
            "/objects/answer.json" => {
                mime = "application/json";
                r#"{"n":42}"#
            }
            "/real/mapped.js" => "export const value='scope'",
            "/real/dynamic" => {
                status = "308 Permanent Redirect\r\nLocation: ../lazy/start.js".into();
                ""
            }
            "/lazy/start.js" => "export {value} from './leaf.js'",
            "/lazy/leaf.js" => "export const value='dynamic'",
            _ => panic!("unexpected {path}"),
        };
        (status, mime.into(), body.as_bytes().to_vec())
    });
    assert_eq!(
        title,
        "true|false|1|2|3|/real/entry.js?q#carry|/real/entry.js?q#replace|/real/dynamic|42|scope|dynamic",
        "{requests:?}"
    );
    assert_eq!(requests.iter().filter(|s| *s == "/start").count(), 1);
    assert_eq!(
        requests.iter().filter(|s| *s == "/real/entry.js?q").count(),
        3
    );
    assert_eq!(requests.iter().filter(|s| *s == "/lazy/leaf.js").count(), 1);
}

#[test]
fn response_checks_precede_following_each_hop() {
    let sockets: Vec<_> = (0..3)
        .map(|_| TcpListener::bind("127.0.0.1:0").unwrap())
        .collect();
    let hosts: Vec<_> = sockets
        .iter()
        .map(|s| format!("http://{}", s.local_addr().unwrap()))
        .collect();
    let (title, requests) = serve_listeners(
        "/page",
        "127.0.0.1",
        sockets,
        None,
        move |path, _, h, _| {
            let (a, b, c) = (&hosts[0], &hosts[1], &hosts[2]);
            if path == "/page" {
                let html=r#"<!doctype html>
            <script>window.log=[];window.onload=()=>document.title=log.join(" ")</script>
            <script type=module src="/begin" onerror="log.push('failed')"></script>
            <script type=module src="OTHER/missing" onerror="log.push('missing')"></script>
            <script type=module crossorigin=use-credentials src="OTHER/credentials" onerror="log.push('credentials')"></script>
            <script type=module src="OTHER/return" onerror="log.push('return')"></script>
            <script type=module src="OTHER/deny" onerror="log.push('deny')"></script>"#.replace("OTHER",b);
                return (
                    "200 OK".into(),
                    "text/html\r\nSet-Cookie: secret=1; Path=/".into(),
                    html.into_bytes(),
                );
            }
            let origin = header(h, "origin").unwrap();
            if path != "/begin" {
                assert!(header(h, "cookie").is_none(), "{path}");
            }
            let mut mime = "text/javascript".to_string();
            let redirect = match path {
                "/begin" => {
                    assert_eq!(origin, a);
                    assert_eq!(header(h, "cookie"), Some("secret=1"));
                    assert_eq!(header(h, "referer"), Some(format!("{a}/page").as_str()));
                    mime += "\r\nReferrer-Policy: no-referrer";
                    format!("{b}/step")
                }
                "/step" | "/repeat" => {
                    assert_eq!(origin, a);
                    assert!(header(h, "referer").is_none());
                    mime += &format!(
                        "\r\nAccess-Control-Allow-Origin: {a}\r\nReferrer-Policy: unsafe-url"
                    );
                    if path == "/step" {
                        "/repeat".into()
                    } else {
                        format!("{c}/dest/root")
                    }
                }
                "/dest/root" => {
                    assert_eq!(origin, "null");
                    assert!(header(h, "referer").is_none());
                    mime += "\r\nAccess-Control-Allow-Origin: null\r\nReferrer-Policy: origin";
                    return (
                        "200 OK".into(),
                        mime,
                        b"import {n} from './child'; log.push(n)".to_vec(),
                    );
                }
                "/dest/child" => {
                    assert_eq!(origin, a);
                    assert_eq!(header(h, "referer"), Some(format!("{c}/").as_str()));
                    mime += "\r\nAccess-Control-Allow-Origin: *";
                    return ("200 OK".into(), mime, b"export const n=42".to_vec());
                }
                "/return" | "/deny" => {
                    mime += "\r\nAccess-Control-Allow-Origin: *";
                    if path == "/return" {
                        format!("{a}/home")
                    } else {
                        format!("{c}/blocked")
                    }
                }
                "/blocked" | "/home" => {
                    assert_eq!(origin, "null");
                    return ("200 OK".into(), mime, b"log.push('unexpected')".to_vec());
                }
                "/missing" => "/unsent".into(),
                "/credentials" => {
                    mime += "\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Credentials: true";
                    "/unsent".into()
                }
                _ => panic!("unexpected {path}"),
            };
            (
                "302 Found".into(),
                format!("{mime}\r\nLocation: {redirect}"),
                vec![],
            )
        },
        |_, _| false,
    );
    assert_eq!(title, "42 missing credentials return deny", "{requests:?}");
    assert_eq!(requests.len(), 12);
}

#[test]
fn final_filename_including_cached_parse_errors() {
    let (title, requests) = serve_raw("/module/error-redirect.html", |path, _, _, _| {
        let (status, mime, body) = match path {
            "/module/error-redirect.html" => (
                "200 OK",
                "text/html",
                r#"<!doctype html>
                <script>
                window.log=[];
                addEventListener('error',e=>log.push(new URL(e.filename).pathname,e.error.name));
                window.onload=()=>document.title=log.join(" ");
                </script>
                <script type=module src="/parse"></script>
                <script type=module src="/parse"></script>
                <script type=module src="/run"></script>"#,
            ),
            "/parse" => ("302 Found\r\nLocation: /final/parse.js", "text/plain", ""),
            "/run" => ("302 Found\r\nLocation: /final/run.js", "text/plain", ""),
            "/final/parse.js" => ("200 OK", "text/javascript", "export const = 0"),
            "/final/run.js" => ("200 OK", "text/javascript", "throw new RangeError('test')"),
            _ => panic!("unexpected {path}"),
        };
        (status.into(), mime.into(), body.as_bytes().to_vec())
    });
    assert_eq!(
        title, "/final/parse.js SyntaxError /final/parse.js SyntaxError /final/run.js RangeError",
        "{requests:?}"
    );
    assert_eq!(requests.len(), 5);
}

#[test]
fn enforce_redirect_limit_and_final_response_constraints() {
    let (title, requests) = serve_raw("/page", |path, _, _, _| {
        let mut mime = "text/javascript";
        let mut status = "200 OK".to_string();
        let body = match path {
            "/page" => {
                mime = "text/html";
                r#"<!doctype html>
                <script>window.log=[];window.onload=()=>document.title=log.join(" ")</script>
                <script type=module src="/limit/20"></script>
                <script type=module src="/limit/21" onerror="log.push('limit')"></script>
                <script type=module src="/multiple" onerror="log.push('multiple')"></script>
                <script type=module src="/integrity" integrity="sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=" onerror="log.push('sri')"></script>
                <script type=module src="/badtype" onerror="log.push('mime')"></script>
                <script type=module src="/invalid" onerror="log.push('invalid')"></script>
                <script type=module src="/badport" onerror="log.push('port')"></script>
                <script type=module src="/missing" onerror="log.push('missing')"></script>
                <script type=module src="/empty#old"></script>"#
            }
            "/limit/0" => "log.push('success')",
            path if path.starts_with("/limit/") => {
                let n = path[7..].parse::<usize>().unwrap();
                status = format!("302 Found\r\nLocation: /limit/{}", n - 1);
                ""
            }
            "/integrity" | "/badtype" => {
                status = format!("302 Found\r\nLocation: /final{path}");
                ""
            }
            "/final/integrity" => "log.push('unexpected')",
            "/final/badtype" => {
                mime = "text/plain";
                "log.push('unexpected')"
            }
            "/multiple" => {
                status = "302 Found\r\nLocation: /blocked\r\nLocation: /other".into();
                ""
            }
            "/invalid" => {
                status = "302 Found\r\nLocation: file:///fixture.mjs".into();
                ""
            }
            "/badport" => {
                status = "302 Found\r\nLocation: http://127.0.0.1:22/".into();
                ""
            }
            "/missing" => {
                status = "302 Found".into();
                ""
            }
            "/empty" => {
                status = "302 Found\r\nLocation: /strip#".into();
                ""
            }
            "/strip" => "log.push(import.meta.url.endsWith('/strip#'))",
            _ => panic!("unexpected {path}"),
        };
        (status, mime.into(), body.as_bytes().to_vec())
    });
    assert_eq!(
        title, "success limit multiple sri mime invalid port missing true",
        "{requests:?}"
    );
    assert_eq!(
        requests.iter().filter(|s| s.starts_with("/limit/")).count(),
        42
    );
    assert_eq!(requests.iter().filter(|s| *s == "/limit/0").count(), 1);
}
