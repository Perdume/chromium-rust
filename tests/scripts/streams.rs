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
            ("streams/readable-streams/templated.any.js", 91),
            ("streams/readable-byte-streams/templated.any.js", 34),
            ("streams/readable-streams/patched-global.any.js", 5),
            ("streams/readable-streams/reentrant-strategies.any.js", 10),
        ],
        516,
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
    let result = fixture(
        "streams/readable-byte-streams/non-transferable-buffers.any.js",
        "",
    );
    assert_eq!(result["status"], 0);
    assert_eq!(result["count"], 4);
    let failures = result["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 4);
    for failure in failures {
        assert!(
            failure[1]
                .as_str()
                .unwrap()
                .contains("WebAssembly is not defined"),
            "{failure}"
        );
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

#[test]
fn piping() {
    passing(
        &[
            ("streams/piping/abort.any.js", 33),
            ("streams/piping/close-propagation-backward.any.js", 16),
            ("streams/piping/close-propagation-forward.any.js", 30),
            ("streams/piping/error-propagation-backward.any.js", 36),
            ("streams/piping/error-propagation-forward.any.js", 32),
            ("streams/piping/flow-control.any.js", 5),
            ("streams/piping/general-addition.any.js", 1),
            ("streams/piping/general.any.js", 14),
            ("streams/piping/multiple-propagation.any.js", 9),
            ("streams/piping/pipe-through.any.js", 43),
            ("streams/piping/then-interception.any.js", 2),
            ("streams/piping/throwing-options.any.js", 8),
            ("streams/piping/transform-streams.any.js", 1),
        ],
        230,
    );
}

#[test]
fn transform_streams() {
    passing(
        &[
            ("streams/transform-streams/backpressure.any.js", 14),
            ("streams/transform-streams/cancel.any.js", 11),
            ("streams/transform-streams/errors.any.js", 21),
            ("streams/transform-streams/flush.any.js", 6),
            ("streams/transform-streams/general.any.js", 26),
            ("streams/transform-streams/lipfuzz.any.js", 20),
            ("streams/transform-streams/patched-global.any.js", 2),
            ("streams/transform-streams/properties.any.js", 6),
            ("streams/transform-streams/reentrant-strategies.any.js", 11),
            ("streams/transform-streams/strategies.any.js", 10),
            ("streams/transform-streams/terminate.any.js", 6),
        ],
        133,
    );
}

#[test]
fn pipeline_preserves_boundaries_and_releases_locks() {
    let source = r#"
    promise_test(async () => {
        const text="x".repeat(65535)+"하늘";
        const input=new Blob([text]).stream();
        const decoder=new TextDecoder();
        const transform=new TransformStream({
            transform(chunk,c){c.enqueue(decoder.decode(chunk,{stream:true}));},
            flush(c){c.enqueue(decoder.decode());}
        });
        let output="";
        const sink=new WritableStream({async write(chunk){await Promise.resolve();output+=chunk;}});
        const complete=input.pipeThrough(transform).pipeTo(sink);
        assert_true(input.locked);
        assert_true(sink.locked);
        gc();
        await complete;
        assert_equals(output,text);
        assert_false(input.locked);
        assert_false(sink.locked);
        assert_false(transform.writable.locked);
        assert_false(transform.readable.locked);
    },"Blob bytes through an asynchronous sink with split UTF-8");
    promise_test(async t=>{
        const a=new AbortController();
        const input=new ReadableStream();
        const sink=new WritableStream();
        const marker={};
        const completion=input.pipeTo(sink,{signal:a.signal,preventCancel:true,preventAbort:true});
        a.abort(marker);
        await promise_rejects_exactly(t,marker,completion);
        assert_false(input.locked);
        assert_false(sink.locked);
        await input.cancel();
        await sink.close();
    },"A cancelled pipe can leave both ends usable");
    "#;
    assert_eq!(
        run(vec![source.into()]),
        json!({"status":0,"count":2,"failures":[]})
    );
}

#[test]
fn rain_example_uses_only_latest_filter() {
    let html = include_str!("../../examples/pipeline.html").replace(
        "</html>",
        r#"<script>
    document.getElementById("n5").click();
    document.getElementById("n10").click();
    </script></html>"#,
    );
    let text = super::parser::run("pipeline", &html);
    assert!(
        text.contains("11:00 15 mm 12:00 11 mm 5개 중 2개 시간대 합계 26 mm"),
        "{text}"
    );
    assert!(!text.contains("10:00 7 mm"), "{text}");
}

#[test]
fn encoding_streams() {
    passing(
        &[
            ("encoding/streams/backpressure.any.js", 4),
            ("encoding/streams/decode-attributes.any.js", 28),
            ("encoding/streams/decode-bad-chunks.any.js", 5),
            ("encoding/streams/decode-ignore-bom.any.js", 12),
            ("encoding/streams/decode-incomplete-input.any.js", 2),
            ("encoding/streams/decode-non-utf8.any.js", 13),
            ("encoding/streams/decode-split-character.any.js", 11),
            ("encoding/streams/encode-bad-chunks.any.js", 6),
            ("encoding/streams/encode-utf8.any.js", 19),
            ("encoding/streams/readable-writable-properties.any.js", 2),
        ],
        102,
    );
    // common/sab.js needs WebAssembly.Memory. Registration stops after
    // the five ArrayBuffer cases, before SAB and the two detached cases.
    assert_eq!(
        fixture("encoding/streams/decode-utf8.any.js", ""),
        json!({"status":1,"count":5,"failures":[]})
    );
}

#[test]
fn encoding_stream_boundaries() {
    let source = r#"
    async function collect(input, ...transforms) {
        let stream = new ReadableStream({start(c) {
            for (const chunk of input) c.enqueue(chunk);
            c.close();
        }});
        for (const transform of transforms) stream = stream.pipeThrough(transform);
        const out=[];
        for await(const value of stream) out.push(value);
        return out;
    }
    promise_test(async () => {
        const encoder = new TextEncoderStream();
        const high = {toString() {gc(); assert_equals(encoder.encoding,"utf-8"); return "\ud83c";}};
        const results = await collect([high,"","\udf08한","\ud800","\ud800"],encoder,new TextDecoderStream());
        assert_array_equals(results,["🌈한","\ufffd","\ufffd"]);
    },"ToString reentry and empty chunks preserve a pending surrogate across GC");
    promise_test(async () => {
        const buffer = new ArrayBuffer(2);
        const view = new Uint8Array(buffer,1);
        view[0] = 65;
        new MessageChannel().port1.postMessage(buffer,[buffer]);
        const part = new DataView(new Uint8Array([1,66,2]).buffer,1,1);
        const results = await collect([buffer,view,part],new TextDecoderStream());
        assert_array_equals(results,["B"]);
    },"Ignore detached inputs and respect the DataView range");
    promise_test(async () => {
        const original = TransformStreamDefaultController.prototype.enqueue;
        try {
            TransformStreamDefaultController.prototype.enqueue = () => {throw Error("overridden")};
            const result = await collect(["abc"], new TextEncoderStream(),new TextDecoderStream());
            assert_array_equals(result,["abc"]);
        } finally { TransformStreamDefaultController.prototype.enqueue = original; }
    },"Native encoders and decoders enqueue internally");
    promise_test(async () => {
        const text = "x".repeat(65535)+"한🌈";
        const input = new Blob([text]).stream().pipeThrough(new TextDecoderStream("utf8",{fatal:true}));
        let out = "";
        for await(const chunk of input) out+=chunk;
        assert_equals(out,text);
    },"Decode across the Blob byte source boundary");
    "#;
    assert_eq!(
        run(vec![source.into()]),
        json!({"status":0,"count":4,"failures":[]})
    );
}
