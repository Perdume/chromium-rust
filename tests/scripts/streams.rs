use super::file_api::{fixture, passing, run};
use serde_json::json;

#[test]
fn readable_streams() {
    passing(
        &[
            ("streams/queuing-strategies.any.js", 20),
            (
                "streams/readable-byte-streams/bad-buffers-and-views.any.js",
                24,
            ),
            (
                "streams/readable-byte-streams/construct-byob-request.any.js",
                16,
            ),
            (
                "streams/readable-byte-streams/enqueue-with-detached-buffer.any.js",
                1,
            ),
            ("streams/readable-byte-streams/general.any.js", 101),
            ("streams/readable-byte-streams/patched-global.any.js", 1),
            ("streams/readable-byte-streams/read-min.any.js", 24),
            (
                "streams/readable-byte-streams/respond-after-enqueue.any.js",
                3,
            ),
            ("streams/readable-byte-streams/tee.any.js", 40),
            ("streams/readable-streams/async-iterator.any.js", 41),
            ("streams/readable-streams/bad-strategies.any.js", 8),
            ("streams/readable-streams/bad-underlying-sources.any.js", 22),
            ("streams/readable-streams/cancel.any.js", 11),
            ("streams/readable-streams/constructor.any.js", 1),
            (
                "streams/readable-streams/count-queuing-strategy-integration.any.js",
                4,
            ),
            ("streams/readable-streams/default-reader.any.js", 29),
            (
                "streams/readable-streams/floating-point-total-queue-size.any.js",
                4,
            ),
            ("streams/readable-streams/tee.any.js", 26),
        ],
        376,
    );
}

// These are WPT failures. Keep them visible until their dependencies exist.
#[test]
fn stream_differences() {
    super::events::check_result_baseline(
        &fixture("streams/readable-streams/general.any.js", ""),
        38,
        include_str!(
            "../../script/tests/upstream/streams/readable-streams/general.any-expected.txt"
        ),
    );
    for (path, count, message) in [
        ("readable-streams/templated", 91, "has a pipeThrough method"),
        (
            "readable-byte-streams/templated",
            34,
            "has a pipeThrough method",
        ),
        (
            "readable-streams/patched-global",
            5,
            "not a callable function",
        ),
        (
            "readable-streams/reentrant-strategies",
            10,
            "not a callable function",
        ),
        (
            "readable-byte-streams/non-transferable-buffers",
            4,
            "WebAssembly is not defined",
        ),
    ] {
        let result = fixture(&format!("streams/{path}.any.js"), "");
        assert_eq!(result["status"], 0, "{path}");
        assert_eq!(result["count"], count, "{path}");
        let failures = result["failures"].as_array().unwrap();
        assert_eq!(
            failures.len(),
            if count == 4 { 4 } else { 1 },
            "{path} {result}"
        );
        for failure in failures {
            assert!(
                failure[1].as_str().unwrap().contains(message),
                "{path} {failure}"
            );
        }
    }
}

#[test]
fn blob_read_boundaries() {
    let source = r#"
    promise_test(async () => {
        const prefix="a".repeat(65531);
        const file=new File(["\uFEFF",prefix,"바다",new Uint8Array([0xe2,0x82])],"utf8");
        const parts=[];
        for await (const part of file.textStream()) parts.push(part);
        assert_greater_than(parts.length,1);
        assert_equals(parts.join(""),prefix+"바다\uFFFD");
    },"UTF-8 across two reads, stripping a BOM and flushing truncated input");
    promise_test(async () => {
        const data=Uint8Array.from({length:70001},(_,i)=>i%251);
        const reader=new Blob([data]).stream().getReader({mode:"byob"});
        const view=new Uint16Array(new ArrayBuffer(72000),4,35000);
        const reading=reader.read(view,{min:35000});
        assert_equals(view.byteLength,0);
        gc();
        const value=(await reading).value;
        assert_equals(value.byteOffset,4);
        assert_equals(value.length,35000);
        assert_equals(new Uint8Array(value.buffer)[70003],data[69999]);
        const last=await reader.read(new DataView(new ArrayBuffer(3),2));
        assert_equals(last.value.getUint8(0),data[70000]);
        assert_true((await reader.read(new Uint32Array(2))).done);
    },"BYOB minimum across two tasks preserves the view offset and trailing byte");
    promise_test(async t=>{
        const s=new Blob(["first"]).stream();
        const r=s.getReader({mode:"byob"});
        const pending=r.read(new Uint16Array(8));
        r.releaseLock();
        const r2=s.getReader();
        await promise_rejects_js(t,TypeError,pending);
        assert_equals(new TextDecoder().decode((await r2.read()).value),"first");
        assert_true((await r2.read()).done);
    },"Switch readers before a queued Blob read");
    promise_test(async t=>{
        const s=new Blob(["abc"]).stream();
        const r=s.getReader({mode:"byob"});
        assert_equals((await r.read(new Uint16Array(4))).value.byteLength,2);
        await promise_rejects_js(t,TypeError,r.read(new Uint16Array(1)));
        await promise_rejects_js(t,TypeError,r.closed);
    },"Reject a partial element at end of stream");
    promise_test(async ()=>{
        const [a,b]=new Blob(["abcdef"]).stream().tee();
        const r=a.getReader({mode:"byob"});
        const read=r.read(new Uint8Array(3));
        const other=b.getReader();
        const chunk=(await read).value;
        chunk.fill(0);
        await Promise.all([r.cancel(),(async()=>{
            let text="";
            for(;;){const {done,value}=await other.read();if(done)break;text+=new TextDecoder().decode(value);}
            assert_equals(text,"abcdef");
        })()]);
    },"Cancel one byte branch while the other continues with its own copy");
    "#;
    assert_eq!(
        run(vec![source.into()]),
        json!({"status":0,"count":5,"failures":[]})
    );
}

#[test]
fn upstream_blob_byob_crash() {
    let html = include_str!("../../script/tests/upstream/FileAPI/blob/Blob-stream-byob-crash.html");
    let original = super::parser::run("byob-original", html);
    assert_eq!(original, "about:blank");
    let marked = html.replace(
        "</script>",
        "document.body.textContent='finished';</script>",
    );
    assert_eq!(super::parser::run("byob", &marked), "about:blank\nfinished");
}

#[test]
fn stream_example_switches_buffer_size() {
    let html = include_str!("../../examples/streams.html").replace(
        "</html>",
        r#"<script>
    document.getElementById("n3").click();
    document.getElementById("n2").click();
    </script></html>"#,
    );
    let text = super::parser::run("stream-demo", &html);
    assert!(text.contains("1회 EB B4 대기 중 2회 84 EB 봄"), "{text}");
    assert!(
        text.contains("5회 8C 람 봄바람 5회 읽기 · 9바이트"),
        "{text}"
    );
}

#[test]
fn writable_streams() {
    passing(
        &[
            ("streams/writable-streams/aborting.any.js", 65),
            ("streams/writable-streams/bad-strategies.any.js", 7),
            ("streams/writable-streams/bad-underlying-sinks.any.js", 14),
            (
                "streams/writable-streams/byte-length-queuing-strategy.any.js",
                1,
            ),
            ("streams/writable-streams/close.any.js", 26),
            ("streams/writable-streams/constructor.any.js", 13),
            ("streams/writable-streams/count-queuing-strategy.any.js", 3),
            ("streams/writable-streams/error.any.js", 5),
            (
                "streams/writable-streams/floating-point-total-queue-size.any.js",
                4,
            ),
            ("streams/writable-streams/general.any.js", 16),
            ("streams/writable-streams/properties.any.js", 8),
            ("streams/writable-streams/reentrant-strategy.any.js", 7),
            ("streams/writable-streams/start.any.js", 8),
            ("streams/writable-streams/write.any.js", 13),
        ],
        190,
    );
}
