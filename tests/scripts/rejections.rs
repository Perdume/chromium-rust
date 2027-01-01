// Chromium Window WPTs with a second origin on the loopback server.
use super::{
    events::{HARNESS, REPORT},
    modules::serve_raw,
    network_fetch::header,
};
use serde_json::{Value, json};
use std::fs;

const FILES: &str = "script/tests/upstream/rejections";
const DIR: &str = "/html/webappapis/scripting/processing-model-2/unhandled-promise-rejections/";

fn upstream(file: &str, count: usize) {
    let page = format!("{DIR}{file}.html");
    let (title, requests) = serve_raw(&page, |path, _, headers, _| {
        let mut mime = "text/javascript";
        let body = match path {
            "/resources/testharness.js" => HARNESS.to_owned(),
            "/resources/testharnessreport.js" => REPORT.to_owned(),
            "/cors/support.js?pipe=sub" => {
                let (_, port) = header(headers, "Host").unwrap().split_once(':').unwrap();
                format!("const CROSSDOMAIN='http://localhost:{port}{DIR}';")
            }
            _ => {
                let file = path.strip_prefix(DIR).unwrap();
                assert!(!file.contains(".."));
                if file.ends_with(".html") {
                    mime = "text/html";
                }
                if let Some(allow) = file.strip_prefix("support/promise-access-control.py?allow=") {
                    if allow == "true" {
                        mime = "text/javascript\r\nAccess-Control-Allow-Origin: *";
                    }
                    let py =
                        fs::read_to_string(format!("{FILES}/support/promise-access-control.py"))
                            .unwrap();
                    py.split("\"\"\"").nth(1).unwrap().to_owned()
                } else {
                    let mut src = fs::read_to_string(format!("{FILES}/{file}")).unwrap();
                    if file == "support/promise-rejection-events.js" {
                        // Exclude only the three cases needing the ImageBitmap decoder.
                        for _ in 0..3 {
                            let call = src.find("p = createImageBitmap(").unwrap();
                            let start = src[..call].rfind("async_test(function(t)").unwrap();
                            let title = call + src[call..].find("\n}, '").unwrap();
                            let end = title + src[title..].find("');\n").unwrap() + 4;
                            src.replace_range(start..end, "");
                        }
                    }
                    src
                }
            }
        };
        ("200 OK".into(), mime.into(), body.into_bytes())
    });
    let result = serde_json::from_str::<Value>(&title)
        .unwrap_or_else(|_| panic!("{page} {title} {requests:?}"));
    assert_eq!(result["count"], count, "{page} {result} {requests:?}");
    assert_eq!(result["status"], 0, "{page} {result}");
    assert_eq!(result["failures"], json!([]), "{page} {result}");
}

#[test]
fn constructor() {
    upstream("promise-rejection-event-constructor", 1);
}
#[test]
fn parsing() {
    upstream("promise-rejection-event-during-parse", 1);
}
#[test]
fn frame_order() {
    upstream("promise-resolution-order", 1);
}
#[test]
fn during_dispatch() {
    upstream("promise-rejection-events-attached-in-event", 1);
}
#[test]
fn callback_error() {
    upstream("promise-rejection-events-onerror", 1);
}
#[test]
fn many_promises() {
    upstream("promise-rejection-events-many-promises", 6);
}
#[test]
fn handlers() {
    upstream("promise-rejection-events", 40);
}
#[test]
fn allowed() {
    upstream("allow-crossorigin", 1);
}
#[test]
fn muted() {
    upstream("disallow-crossorigin", 3);
}

#[test]
fn trusted_events_and_internal_promises() {
    let (title, _) = serve_raw("/promise", |_, _, _, _| {
        ("200 OK".into(),"text/html".into(),br#"<!doctype html><title>waiting</title><script>
    const log=[], reason={};
    const promise=Promise.reject(reason);
    onunhandledrejection=e=>{
        e.preventDefault();
        log.push(e instanceof PromiseRejectionEvent && e.promise===promise && e.reason===reason &&
            e.target===window && e.isTrusted && e.cancelable && !e.bubbles && e.defaultPrevented);
    };
    onrejectionhandled=e=>{
        e.preventDefault();
        log.push(e.promise===promise && e.reason===reason && e.isTrusted && !e.cancelable && !e.defaultPrevented);
    };
    const early=Promise.reject();
    queueMicrotask(()=>early.catch(()=>{}));
    new ReadableStream().getReader().releaseLock();
    new WritableStream().getWriter().releaseLock();
    new ReadableStream({start(c){c.error('internal')}}).getReader();
    new WritableStream({start(c){c.error('internal')}}).getWriter();
    setTimeout(()=>{promise.catch(()=>log.push('catch'));promise.catch(()=>{});},5);
    setTimeout(()=>document.title=log.join(','),10);
    </script>"#.to_vec())
    });
    assert_eq!(title, "true,catch,true");
}

#[test]
fn coalesce_and_requeue_toggle() {
    let (title, _) = serve_raw("/toggle", |_, _, _, _| {
        ("200 OK".into(),"text/html".into(),br#"<!doctype html><title>waiting</title>
    <details open ontoggle="log.push('parser-'+event.newState)"></details>
    <script>
    const log=[],a=document.createElement('details'),b=document.createElement('details');
    a.ontoggle=e=>{
        if(e instanceof ToggleEvent && e.isTrusted && e.source===null && a instanceof HTMLDetailsElement)
            log.push('a-'+e.oldState+'-'+e.newState);
    };
    b.ontoggle=e=>log.push('b-'+e.newState);
    a.open=true;
    b.open=true;
    a.open=false;
    log.push(String(a.open));
    setTimeout(()=>document.title=log.join(','),1);
    </script>"#.to_vec())
    });
    assert_eq!(title, "false,parser-open,b-open,a-closed-closed");
}

#[test]
fn same_url_in_muted_and_cors_scripts() {
    let (title, _) = serve_raw("/origins", |path, _, headers, _| {
        if path == "/external.js" {
            return (
                "200 OK".into(),
                "text/javascript\r\nAccess-Control-Allow-Origin: *".into(),
                br#"
            Promise.reject('immediate');
            Promise.resolve().then(()=>{throw 'chain'});
            setTimeout(()=>Promise.reject('timer'),5);
            "#
                .to_vec(),
            );
        }
        let (_, port) = header(headers, "Host").unwrap().split_once(':').unwrap();
        (
            "200 OK".into(),
            "text/html".into(),
            format!(
                r#"<!doctype html><title>waiting</title>
        <script>const log=[];onunhandledrejection=e=>log.push(e.reason);</script>
        <script src="http://localhost:{port}/external.js"></script>
        <script crossorigin src="http://localhost:{port}/external.js"></script>
        <script>setTimeout(()=>document.title=log.join(','),15);</script>"#
            )
            .into_bytes(),
        )
    });
    assert_eq!(title, "immediate,chain,timer");
}
