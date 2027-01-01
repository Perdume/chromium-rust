use super::events::{HARNESS, REPORT, run_window};
use serde_json::{Value, json};
use std::{fs, path::Path};

const ROOT: &str = "script/tests/upstream";

// Run each original script with its declared helper scripts, in order.
// The Window has an HTML body and a virtual clock for queued file tasks.
// WPT subset-tests.js reads location.search to choose its declared variant.
fn run(sources: Vec<String>) -> Value {
    let mut scripts = vec![json!(HARNESS), json!(REPORT)];
    scripts.extend(sources.into_iter().map(Value::String));
    scripts.extend([
        json!({"phase":"interactive"}),
        json!({"phase":"DOMContentLoaded"}),
        json!({"phase":"complete"}),
    ]);
    let result = run_window(
        json!({"virtualTime":true,"nodes":[{"tagName":"html","children":[1,2]},{"tagName":"head"},{"tagName":"body"}],"parents":[null,0,0],"selectors":{},"scripts":scripts,"pumpMs":5000}),
    );
    serde_json::from_str(&result).unwrap_or_else(|_| panic!("Missing completion report: {result}"))
}

fn fixture(path: &str, query: &str) -> Value {
    let file = Path::new(ROOT).join(path);
    let source = fs::read_to_string(&file).unwrap();
    let mut scripts = vec![];
    if !query.is_empty() {
        assert!(
            source
                .lines()
                .any(|line| line == format!("// META: variant={query}"))
        );
        scripts.push(format!(
            "self.location=new URL('https://example.test/{path}{query}');"
        ));
    }
    for helper in source
        .lines()
        .filter_map(|s| s.strip_prefix("// META: script="))
    {
        let path = if let Some(abs) = helper.strip_prefix('/') {
            Path::new(ROOT).join(abs)
        } else {
            file.parent().unwrap().join(helper)
        };
        scripts.push(fs::read_to_string(path).unwrap());
    }
    scripts.push(source);
    run(scripts)
}

fn passing(cases: &[(&str, usize)], expected: usize) {
    for &(path, count) in cases {
        assert_eq!(
            fixture(path, ""),
            json!({"status":0,"count":count,"failures":[]}),
            "{path}"
        );
    }
    assert_eq!(cases.iter().map(|(_, n)| n).sum::<usize>(), expected);
}

#[test]
fn upstream_fileapi() {
    passing(
        &[
            ("FileAPI/blob/Blob-array-buffer.any.js", 5),
            ("FileAPI/blob/Blob-bytes.any.js", 5),
            ("FileAPI/blob/Blob-constructor-detached-buffer.any.js", 4),
            ("FileAPI/blob/Blob-constructor-dom.window.js", 4),
            ("FileAPI/blob/Blob-constructor-endings.any.js", 11),
            ("FileAPI/blob/Blob-constructor.any.js", 73),
            ("FileAPI/blob/Blob-slice-overflow.any.js", 4),
            ("FileAPI/blob/Blob-slice.any.js", 150),
            ("FileAPI/blob/Blob-text.any.js", 8),
            ("FileAPI/file/File-constructor-endings.any.js", 11),
            ("FileAPI/file/File-constructor.any.js", 51),
            ("FileAPI/fileReader.any.js", 4),
            (
                "FileAPI/reading-data-section/Determining-Encoding.any.js",
                6,
            ),
            (
                "FileAPI/reading-data-section/FileReader-event-handler-attributes.any.js",
                6,
            ),
            (
                "FileAPI/reading-data-section/FileReader-multiple-reads.any.js",
                8,
            ),
            ("FileAPI/reading-data-section/filereader_abort.any.js", 3),
            ("FileAPI/reading-data-section/filereader_error.any.js", 1),
            ("FileAPI/reading-data-section/filereader_events.any.js", 2),
            (
                "FileAPI/reading-data-section/filereader_readAsArrayBuffer.any.js",
                1,
            ),
            (
                "FileAPI/reading-data-section/filereader_readAsBinaryString.any.js",
                1,
            ),
            (
                "FileAPI/reading-data-section/filereader_readAsDataURL.any.js",
                4,
            ),
            (
                "FileAPI/reading-data-section/filereader_readAsText.any.js",
                2,
            ),
            (
                "FileAPI/reading-data-section/filereader_readystate.any.js",
                1,
            ),
            ("FileAPI/reading-data-section/filereader_result.any.js", 12),
            ("FileAPI/unicode.any.js", 4),
        ],
        381,
    );
}

#[test]
fn upstream_xhr() {
    passing(
        &[
            ("xhr/formdata/append.any.js", 7),
            ("xhr/formdata/constructor.any.js", 1),
            ("xhr/formdata/delete.any.js", 3),
            ("xhr/formdata/foreach.any.js", 4),
            ("xhr/formdata/get.any.js", 6),
            ("xhr/formdata/has.any.js", 3),
            ("xhr/formdata/iteration.any.js", 3),
            ("xhr/formdata/set-blob.any.js", 6),
            ("xhr/formdata/set.any.js", 7),
        ],
        40,
    );
}

#[test]
fn upstream_webmessaging() {
    passing(
        &[
            ("webmessaging/Channel_postMessage_Blob.any.js", 1),
            ("webmessaging/Channel_postMessage_DataCloneErr.any.js", 1),
            ("webmessaging/Channel_postMessage_clone_port.any.js", 2),
            (
                "webmessaging/Channel_postMessage_clone_port_error.any.js",
                1,
            ),
            (
                "webmessaging/Channel_postMessage_event_properties.any.js",
                1,
            ),
            (
                "webmessaging/Channel_postMessage_ports_readonly_array.any.js",
                1,
            ),
            ("webmessaging/Channel_postMessage_target_source.any.js", 1),
            (
                "webmessaging/Channel_postMessage_with_transfer_entangled.any.js",
                1,
            ),
            (
                "webmessaging/Channel_postMessage_with_transfer_incoming_messages.any.js",
                1,
            ),
            (
                "webmessaging/Channel_postMessage_with_transfer_outgoing_messages.any.js",
                1,
            ),
            ("webmessaging/MessagePort_initial_disabled.any.js", 1),
            ("webmessaging/MessagePort_onmessage_start.any.js", 1),
        ],
        13,
    );
}

#[test]
fn upstream_encoding() {
    passing(
        &[
            ("encoding/api-basics.any.js", 6),
            ("encoding/api-replacement-encodings.any.js", 6),
            ("encoding/api-surrogates-utf8.any.js", 6),
            ("encoding/iso-2022-jp-decoder.any.js", 34),
            ("encoding/textdecoder-arguments.any.js", 4),
            ("encoding/textdecoder-byte-order-marks.any.js", 3),
            ("encoding/textdecoder-eof.any.js", 2),
            ("encoding/textdecoder-fatal-streaming.any.js", 2),
            ("encoding/textdecoder-fatal.any.js", 36),
            ("encoding/textdecoder-ignorebom.any.js", 4),
            ("encoding/textdecoder-labels.any.js", 222),
            ("encoding/textdecoder-mistakes.any.js", 87),
            ("encoding/textdecoder-utf16-surrogates.any.js", 10),
            ("encoding/textencoder-constructor-non-utf.any.js", 79),
            ("encoding/textencoder-utf16-surrogates.any.js", 7),
        ],
        508,
    );
}

#[test]
fn encoding_variants() {
    for (name, total) in [
        ("api-invalid-label", 3421usize),
        ("textdecoder-fatal-single-byte", 7168),
    ] {
        for start in (0..total).step_by(1000) {
            let count = 1000.min(total - start);
            let end = if count == 1000 {
                (start + count).to_string()
            } else {
                "last".to_owned()
            };
            let variant = format!("?{}-{end}", start + 1);
            assert_eq!(
                fixture(&format!("encoding/{name}.any.js"), &variant),
                json!({"status":0,"count":count,"failures":[]}),
                "{name}{variant}"
            );
        }
    }
}

#[test]
fn known_file_api_differences() {
    let dir = "FileAPI/reading-data-section";
    let script = fs::read_to_string(format!(
        "{ROOT}/{dir}/filereader_readAsText_blob_type_charset.any.js"
    ))
    .unwrap();
    let expected = fs::read_to_string(format!(
        "{ROOT}/{dir}/filereader_readAsText_blob_type_charset.any-expected.txt"
    ))
    .unwrap();
    super::events::check_baseline(&script, 3, &expected);
    // The stream interface isn't implemented. Do not count this case as a pass.
    assert_eq!(
        fixture("FileAPI/blob/Blob-newobject.any.js", ""),
        json!({"status":0,"count":4,"failures":[["Blob.stream() returns [NewObject]","not a callable function"]]})
    );
}

#[test]
fn encoding_without_shared_memory() {
    // WPT common/sab.js needs WebAssembly.Memory even to run the shared cases.
    // Fail on any new mismatch, skipped test or change to these prerequisites.
    for (name, total, known) in [
        ("encodeInto", 111, 54),
        ("textdecoder-copy", 2, 1),
        ("textdecoder-streaming", 32, 16),
    ] {
        let result = fixture(&format!("encoding/{name}.any.js"), "");
        assert_eq!(result["status"], 0);
        assert_eq!(result["count"], total);
        let failures = result["failures"].as_array().unwrap();
        assert_eq!(failures.len(), known);
        for failure in failures {
            assert!(
                failure[0].as_str().unwrap().contains("SharedArrayBuffer"),
                "{failure}"
            );
            assert_eq!(failure[1], "not a constructor");
        }
    }
}

#[test]
fn browser_file_documents() {
    for (dir, name, count) in [
        ("blob", "Blob-array-buffer-data-isolation", 5),
        ("blob", "Blob-constructor-endings", 34),
        ("file", "File-constructor-endings", 34),
        ("file", "File-lastModified", 1),
    ] {
        let html = fs::read_to_string(format!("{ROOT}/FileAPI/{dir}/{name}.html"))
            .unwrap()
            .replace(
                r#"<script src="/resources/testharness.js"></script>"#,
                &format!("<script>{HARNESS}</script>"),
            )
            .replace(
                r#"<script src="/resources/testharnessreport.js"></script>"#,
                &format!("<script>{REPORT}</script>"),
            );
        let path = std::env::temp_dir().join(format!("{}-{name}.html", std::process::id()));
        fs::write(&path, html).unwrap();
        let out = std::process::Command::new(super::binary())
            .env("PATH", "")
            .env_remove("DISPLAY")
            .args(["--headless", "--virtual-time-budget=5000", "--file"])
            .arg(&path)
            .output()
            .unwrap();
        fs::remove_file(path).unwrap();
        assert!(out.status.success(), "{out:?}");
        let text = String::from_utf8(out.stdout).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(text.lines().next().unwrap()).ok(),
            Some(json!({"status":0,"count":count,"failures":[]})),
            "{name}: {text}"
        );
    }
}

#[test]
fn cross_api_snapshots_and_reentrancy() {
    let source = r#"
    promise_test(async () => {
        const input = new Uint8Array([0,65,66,0]);
        const view = new DataView(input.buffer,1,2);
        const b = new Blob([view, {toString(){ input[1]=88; return 'C'; }}],
            {get type(){input[2]=89; return "TEXT/PLAIN";}});
        input.fill(0);
        const file = new File([b],"한글.txt",{type:b.type,lastModified:1003});
        const copy = structuredClone({file, nested:[file]});
        assert_not_equals(copy.file,file);
        assert_equals(copy.file,copy.nested[0]);
        assert_equals(copy.file.lastModifiedDate.getTime(),1003);
        assert_equals(copy.file.type,"text/plain");
        assert_equals(await copy.file.text(),"XYC");
        assert_equals(await file.slice(0.5,1.5).text(),"XY");
        assert_false(file.slice(0,1) instanceof File);
        const out = await b.bytes();
        out.fill(0);
        assert_equals(await b.text(),"XYC");
    },"File snapshot timing, cloned file metadata and independent reads");
    test(() => {
        const a = new Uint8Array([0,1,2,3]);
        const obj = {a,b:new DataView(a.buffer,1,2)};
        obj.self = obj;
        Object.defineProperty(obj, 'last', {enumerable:true,get(){a[1]=27;return 1;}});
        assert_throws_dom("DataCloneError",()=>structuredClone(obj,{transfer:[a.buffer,a.buffer]}));
        assert_throws_dom("DataCloneError",()=>structuredClone([obj,()=>{}],{transfer:[a.buffer]}));
        assert_equals(a.byteLength,4);
        const result = structuredClone(obj,{transfer:[a.buffer]});
        assert_equals(a.byteLength,0);
        assert_equals(result.self,result);
        assert_equals(result.b.buffer,result.a.buffer);
        assert_equals(result.b.getUint8(0),27);
        assert_equals(result.b.getUint8(1),2);
    },"Preserve cycles and backing stores and check for failure before transfer");
    async_test(t=>{
        const trace=[];
        const r=new FileReader();
        r.onabort = t.step_func(()=>{trace.push("abort");r.readAsText(new Blob(["new"]));});
        r.onloadstart=t.step_func(()=>trace.push("start"));
        r.onload=t.step_func(e=>{
            assert_true(e instanceof ProgressEvent);
            assert_equals(e.total,3);
            assert_equals(e.loaded,3);
            assert_equals(r.result,"new");
            trace.push("load");
        });
        r.onloadend=t.step_func_done(()=>assert_array_equals(trace,["abort","start","load"]));
        r.readAsText(new Blob(["old"]));
        r.abort();
    },"Restarting on abort invalidates old notifications");
    test(()=>{
        const e = new TextEncoder();
        const bytes = new Uint8Array(5);
        const first = e.encodeInto("한🌿",bytes);
        assert_equals(first.read,1);
        assert_equals(first.written,3);
        assert_array_equals(bytes,[237,149,156,0,0]);
        const next=e.encodeInto("🌿",bytes);
        assert_equals(next.read,2);
        assert_equals(next.written,4);
        const decoder = new TextDecoder();
        assert_equals(decoder.decode(bytes.subarray(0,2),{stream:true}),"");
        bytes[0]=0;
        assert_equals(decoder.decode(bytes.subarray(2,4)),"🌿");
    },"UTF-16 units, scalar boundaries and partial UTF-8 input");
    "#;
    assert_eq!(
        run(vec![source.into()]),
        json!({"status":0,"count":4,"failures":[]})
    );
}

#[test]
fn byte_example_uses_latest_selection() {
    let html = include_str!("../../examples/bytes.html").replace(
        "</html>",
        r#"<script>
        document.getElementById("sun").click();
        document.getElementById("mix").click();
    </script></html>"#,
    );
    let text = super::parser::run("bytes", &html);
    assert!(text.contains("서울 7 EC 84 9C EC 9A B8 20 37"), "{text}");
    assert!(
        text.contains("4글자 · 8바이트") && text.contains("파일 읽기 완료"),
        "{text}"
    );
}
