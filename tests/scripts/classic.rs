// External classic scripts, executed through the parser or inserted by JS.
use super::{
    events::{HARNESS, REPORT},
    modules::serve_raw,
    network_fetch::header,
};
use serde_json::json;
use std::fs;

const DIR: &str = "/html/semantics/scripting-1/the-script-element/";
const FILES: &str = "script/tests/upstream/script-element-network";

fn upstream(file: &str, count: usize) {
    let (title, requests) = serve_raw(&format!("{DIR}{file}"), |path, method, h, _| {
        assert_eq!(method, "GET");
        let mut status = "200 OK";
        let mut mime = "text/javascript".to_owned();
        let body = match path {
            "/resources/testharness.js" => HARNESS.into(),
            "/resources/testharnessreport.js" => REPORT.into(),
            _ if path.starts_with("/fetch/api/resources/redirect.py?location=") => {
                let location = path.split_once("location=").unwrap().1;
                status = "302 Found";
                mime += &format!("\r\nLocation: {location}");
                String::new()
            }
            _ => {
                let (path, params) = path.split_once('?').unwrap_or((path, ""));
                let name = path.strip_prefix(DIR).unwrap();
                assert!(!name.contains(".."));
                let mut body = fs::read_to_string(format!("{FILES}/{name}")).unwrap();
                if name.ends_with(".html") {
                    mime = "text/html".into();
                    if name == "muted-errors.sub.html" {
                        // Skip test3 only. It requires a second browsing
                        // context to populate a shared HTTP cache.
                        for (start, end) in [
                            ("var test3", "var test4"),
                            ("<iframe", "<script src=\"/fetch/"),
                        ] {
                            let i = body.find(start).unwrap();
                            let j = body[i..].find(end).unwrap();
                            body.replace_range(i..i + j, "");
                        }
                        let port = header(h, "host").unwrap().split_once(':').unwrap().1;
                        body = body
                            .replace("{{host}}", "127.0.0.1")
                            .replace("{{domains[www2]}}", "localhost")
                            .replace("{{ports[http][0]}}", port);
                    }
                } else if name == "cacheable-script-throw.py" {
                    mime += "\r\nCache-Control: public, max-age=100";
                    body = body
                        .split_once("body = u\"")
                        .unwrap()
                        .1
                        .split('"')
                        .next()
                        .unwrap()
                        .to_owned();
                } else if !params.is_empty() {
                    status = match params {
                        "pipe=status(404)" => "404 Not Found",
                        "pipe=status(503)" => "503 Unavailable",
                        _ => panic!("{params}"),
                    };
                }
                body
            }
        };
        (status.to_owned(), mime, body.into_bytes())
    });
    let result = serde_json::from_str::<serde_json::Value>(&title)
        .unwrap_or_else(|_| panic!("{file}: {title} {requests:?}"));
    assert_eq!(
        result,
        json!({"status":0,"count":count,"failures":[]}),
        "{file}: {requests:?}"
    );
}

#[test]
fn attributes_and_status() {
    upstream("script-crossorigin.html", 1);
    upstream("script-referrerpolicy-idl.html", 1);
    upstream("script-error-status-fires-error.html", 2);
}

#[test]
fn muted_errors_and_redirect_taint() {
    upstream("muted-errors.sub.html", 6);
}

#[test]
fn parser_and_dynamic_cors_checks() {
    let (title, requests) = serve_raw("/page?a", |path, _, h, _| {
        let port = header(h, "host").unwrap().split_once(':').unwrap().1;
        let origin = format!("http://127.0.0.1:{port}");
        let cross = format!("http://localhost:{port}");
        let mut mime = "text/javascript".to_owned();
        let mut status = "200 OK";
        let body = match path {
            "/page?a" => {
                mime = "text/html\r\nSet-Cookie: private=yes; Path=/".into();
                return (status.into(),mime,format!(r#"<body><script>let log=''</script>
                <script src="{cross}/plain"></script>
                <script src="{cross}/corp" onerror="log+='B'"></script>
                <script src="{cross}/html" onerror="log+='M'"></script>
                <script src="{cross}/deny" crossorigin onerror="log+='D'"></script>
                <script src="{cross}/wildcard" crossorigin="USE-CREDENTIALS" onerror="log+='W'"></script>
                <script src="{cross}/credentialed" crossorigin="use-credentials"></script>
                <script src="{cross}/sri" integrity="sha256-YQ==" onerror="log+='S'"></script>
                <script src="/redirect" integrity="sha256-YQ==" onerror="log+='R'"></script>
                <script src="{cross}/redirect-deny" crossorigin onerror="log+='X'"></script>
                <script>
                  const s=document.createElement('script');
                  s.src="{cross}/dynamic";s.crossOrigin='bad';s.referrerPolicy="no-referrer";
                  s.charset="windows-1252";
                  s.onload=()=>document.title=log;
                  s.onerror=()=>document.title='fail';
                  document.body.appendChild(s);
                </script>"#).into_bytes());
            }
            "/plain" | "/corp" | "/html" => {
                assert_eq!(header(h, "origin"), None);
                assert_eq!(header(h, "referer").unwrap(), format!("{origin}/"));
                if path == "/corp" {
                    mime += "\r\nCross-Origin-Resource-Policy: same-origin";
                }
                if path == "/html" {
                    mime = "text/html".into();
                }
                "log+='A'"
            }
            "/redirect" | "/redirect-deny" => {
                status = "302 Found";
                mime += &format!("\r\nLocation: {cross}/blocked");
                if path == "/redirect" {
                    assert_eq!(header(h, "cookie"), Some("private=yes"));
                }
                ""
            }
            "/deny" | "/credentialed" | "/wildcard" | "/dynamic" => {
                assert_eq!(header(h, "origin"), Some(origin.as_str()));
                if path == "/credentialed" {
                    mime += &format!(
                        "\r\nAccess-Control-Allow-Origin: {origin}\r\nAccess-Control-Allow-Credentials: true"
                    );
                } else if path != "/deny" {
                    mime += "\r\nAccess-Control-Allow-Origin: *";
                }
                if path == "/dynamic" {
                    assert_eq!(header(h, "referer"), None);
                    return (status.into(), mime, b"log+='\x80'".to_vec());
                }
                "log+='C'"
            }
            _ => panic!("{path}"),
        };
        if path != "/redirect" {
            assert_eq!(header(h, "cookie"), None);
        }
        (status.into(), mime, body.as_bytes().to_vec())
    });
    assert_eq!(title, "ABMDWCSRX€", "{requests:?}");
}

#[test]
fn imports_from_redirected_scripts_use_final_source_even_in_timer() {
    for dynamic in [true, false] {
        let (title, requests) = serve_raw("/doc?q", move |path, _, h, _| {
            let origin = format!("http://{}", header(h, "host").unwrap());
            let (status, mime, body) = match path {
                "/doc?q" => (
                    "200 OK",
                    "text/html",
                    if dynamic {
                        r#"<body><script>let s=document.createElement('script');s.src='/first#part';s.referrerPolicy='unsafe-url';document.body.append(s)</script>"#
                    } else {
                        r#"<script src="/first#part" referrerpolicy="unsafe-url"></script>"#
                    },
                ),
                "/first" => {
                    assert_eq!(header(h, "referer").unwrap(), format!("{origin}/doc?q"));
                    (
                        "302 Found",
                        "text/javascript\r\nLocation: /dir/target.js?a#x\r\nReferrer-Policy: no-referrer",
                        "",
                    )
                }
                "/dir/target.js?a" => {
                    assert_eq!(header(h, "referer"), None);
                    (
                        "200 OK",
                        "text/javascript\r\nReferrer-Policy: no-referrer",
                        r#"setTimeout(async()=>{document.title=(await import('./sub.js')).value},20)"#,
                    )
                }
                "/dir/sub.js" => {
                    assert_eq!(
                        header(h, "referer").unwrap(),
                        format!("{origin}/dir/target.js?a")
                    );
                    ("200 OK", "text/javascript", "export const value='loaded'")
                }
                _ => panic!("{path}"),
            };
            (status.into(), mime.into(), body.as_bytes().to_vec())
        });
        assert_eq!(title, "loaded", "{dynamic}: {requests:?}");
    }
}

#[test]
fn dynamic_opaque_script_hides_error_value_and_base() {
    let (title, requests) = serve_raw("/dynamic", |path, _, h, _| {
        let port = header(h, "host").unwrap().split_once(':').unwrap().1;
        let (mime, body) = match path {
            "/dynamic" => (
                "text/html",
                format!(
                    r#"<body><script>
                let log='';
                window.onerror=(msg,file,line,col,value)=>{{
                  if(msg==='Script error.' && !file && !line && !col && value===null)log+='muted';
                }};
                const s=document.createElement('script');
                s.src='http://localhost:{port}/hidden.js';
                s.onload=async()=>{{
                  try{{await loadRelative()}}catch{{log+=' blocked'}}
                  document.title=log+' '+(await loadAbsolute()).value
                }};
                document.body.append(s);
            </script>"#
                ),
            ),
            "/hidden.js" => (
                "text/javascript",
                format!(
                    r#"
                function loadRelative(){{return import('./blocked.js')}}
                function loadAbsolute(){{return import('http://127.0.0.1:{port}/ok.js')}}
                throw {{toString(){{log+='leak';return 'private'}}}}
            "#
                ),
            ),
            "/ok.js" => {
                assert_eq!(header(h, "referer"), None);
                ("text/javascript", "export const value='loaded'".into())
            }
            _ => panic!("{path}"),
        };
        ("200 OK".into(), mime.into(), body.into_bytes())
    });
    assert_eq!(title, "muted blocked loaded", "{requests:?}");
}

#[test]
fn cors_visible_errors_use_original_url_without_fragment() {
    let (title, requests) = serve_raw("/visible-errors", |path, _, h, _| {
        let port = header(h, "host").unwrap().split_once(':').unwrap().1;
        let (status, mime, body) = match path {
            "/visible-errors" => (
                "200 OK",
                "text/html",
                format!(
                    r#"
                <script>
                  let value={{}};
                  addEventListener('error',e=>document.title=
                    String(e.error===value && e.filename==='http://localhost:{port}/original?x'));
                </script>
                <script crossorigin src="http://localhost:{port}/original?x#hash"></script>
            "#
                ),
            ),
            "/original?x" => (
                "302 Found",
                "text/javascript\r\nAccess-Control-Allow-Origin: *\r\nLocation: /visible.js",
                "".into(),
            ),
            "/visible.js" => (
                "200 OK",
                "text/javascript\r\nAccess-Control-Allow-Origin: *",
                "throw value".into(),
            ),
            _ => panic!("{path}"),
        };
        (status.into(), mime.into(), body.into_bytes())
    });
    assert_eq!(title, "true", "{requests:?}");
}

#[test]
fn invalid_selector_errors_precede_matching() {
    let (title, _) = serve_raw("/selectors", |_, _, _, _| {
        ("200 OK".into(),"text/html".into(),br#"
        <body id=":::" data-key="a,b"><script>
            let count=0;
            for(let selector of ['', '   ', 'div,', ',body', ':::', 'body:','div.']) {
                for(let method of ['querySelector','querySelectorAll']){
                    try{document[method](selector)}catch(e){if(e.name==='SyntaxError') count++}
                }
            }
            if(document.getElementById(':::')===document.body && document.querySelector('body,span')===document.body)document.title=String(count);
        </script>"#.to_vec())
    });
    assert_eq!(title, "14");
}
