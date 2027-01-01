use super::file_api::{fixture, passing, run};
use serde_json::json;

#[test]
fn memory_js_api() {
    passing(
        &[
            ("wasm/jsapi/memory/buffer.any.js", 4),
            ("wasm/jsapi/memory/constructor-shared.tentative.any.js", 3),
            ("wasm/jsapi/memory/constructor.any.js", 24),
            ("wasm/jsapi/memory/grow.any.js", 19),
            ("wasm/jsapi/memory/toString.any.js", 2),
            ("wasm/jsapi/memory/to-fixed-length-buffer.any.js", 2),
            ("wasm/jsapi/memory/to-fixed-length-buffer-shared.any.js", 1),
            ("wasm/jsapi/memory/to-resizable-buffer.any.js", 5),
            ("wasm/jsapi/memory/to-resizable-buffer-shared.any.js", 3),
        ],
        63,
    );
    // The reference V8 requires initial, not the tentative minimum property.
    for (name, count) in [("constructor-types", 3), ("type", 6)] {
        let path = format!("wasm/jsapi/memory/{name}.tentative.any");
        let expected =
            std::fs::read_to_string(format!("script/tests/upstream/{path}-expected.txt")).unwrap();
        super::events::check_result_baseline(&fixture(&format!("{path}.js"), ""), count, &expected);
    }
}

#[test]
fn buffer_ownership_and_growth() {
    let source = r#"
    test(() => {
        const memory = new WebAssembly.Memory({initial:1,maximum:2});
        const a = memory.buffer;
        const b = new ArrayBuffer(4);
        new Uint8Array(a)[1] = 42;
        assert_throws_js(TypeError,()=>a.transfer());
        assert_throws_dom("DataCloneError",()=>structuredClone([a,b],{transfer:[b,a]}));
        assert_equals(b.byteLength,4);
        assert_throws_dom("DataCloneError",()=>new MessageChannel().port1.postMessage(a,[a]));
        const clone = structuredClone(a);
        assert_equals(new Uint8Array(clone)[1],42);
        assert_equals(memory.grow(0),1);
        assert_true(a.detached);
        assert_equals(memory.grow(1),1);
        const view = new Uint8Array(memory.buffer);
        assert_equals(view[1],42);
        assert_equals(view[65536],0);
    },"An untransferable memory buffer cannot partly detach a transfer list");
    test(() => {
        const memory = new WebAssembly.Memory({initial:1, maximum:3, shared:true});
        const first=memory.buffer;
        assert_equals(memory.grow(0),1);
        assert_equals(memory.buffer,first);
        const a = new Uint8Array(first);
        assert_equals(memory.grow(1),1);
        const second=memory.buffer;
        assert_equals(memory.grow(1),2);
        const last=new Uint8Array(memory.buffer);
        gc();
        a[4] = 23;
        last[5] = 42;
        assert_equals(a[5],42);
        assert_equals(last[4],23);
        assert_equals(first.maxByteLength,65536);
        assert_equals(second.maxByteLength,131072);
        assert_false(first.growable);
        assert_throws_js(RangeError,()=>new Uint8Array(first,65536,1));
        assert_throws_js(TypeError,()=>first.grow(131072));
        assert_throws_js(RangeError,()=>memory.grow(1));
        assert_equals(memory.buffer,last.buffer);
    },"Old shared buffers remain bounded aliases");
    test(() => {
        const memory = new WebAssembly.Memory({address:"i64",initial:0n,maximum:2n});
        assert_throws_js(TypeError,()=>memory.grow(1));
        assert_throws_js(TypeError,()=>memory.grow(-1n));
        assert_throws_js(TypeError,()=>memory.grow(1n<<64n));
        assert_equals(memory.grow({valueOf(){memory.grow(1n);return 1n;}}),1n);
        assert_equals(memory.buffer.byteLength,131072);
        const before=memory.buffer;
        assert_throws_js(RangeError,()=>memory.grow(1n));
        assert_equals(memory.buffer,before);
    },"Memory64 uses BigInt and observes growth during argument conversion");
    test(() => {
        assert_throws_js(RangeError,()=>new WebAssembly.Memory({initial:1025}));
        assert_throws_js(RangeError,()=>new WebAssembly.Memory({initial:0,maximum:65537}));
        assert_throws_js(TypeError,()=>new WebAssembly.Memory({initial:0,address:"x"}));
        const x=new WebAssembly.Memory({initial:0,maximum:65536});
        assert_throws_js(RangeError,()=>x.grow(1025));
        assert_equals(x.buffer.byteLength,0);
        assert_false("Memory" in globalThis);
    },"Worker quota and namespace");
    "#;
    assert_eq!(
        run(vec![source.into()]),
        json!({"status":0,"count":4,"failures":[]})
    );
}

#[test]
fn memory_example_switches_storage() {
    for (kind, times, size, expected) in [
        ("normal", 1, 128, "분리됨 현재 첫 바이트 43"),
        ("variable", 2, 192, "192 KiB · 첫 값 44 현재 첫 바이트 44"),
        ("growing", 3, 256, "256 KiB · 첫 값 45 현재 첫 바이트 45"),
        ("shared", 2, 192, "64 KiB · 첫 값 44 현재 첫 바이트 44"),
        ("shared", 4, 64, "64 KiB · 첫 값 42 현재 첫 바이트 42"),
    ] {
        let html = include_str!("../../examples/memory.html").replace(
            "</html>",
            &format!(
                r#"<script>
            document.getElementById("{kind}").click();
            for(let k=0;k<{times};k++) document.getElementById("grow").click();
            </script></html>"#
            ),
        );
        let text = super::parser::run("memory", &html);
        assert!(
            text.contains(&format!("{size} KiB")) && text.contains(expected),
            "{text}"
        );
    }
}

#[test]
fn resizable_memory_aliases_and_limits() {
    let source = r#"
    const page=65536;
    test(() => {
        const m = new WebAssembly.Memory({initial:1,maximum:4});
        const fixed=m.buffer;
        new Uint8Array(fixed)[42]=57;
        const b=m.toResizableBuffer();
        const run=new Uint8Array(b);
        const first=new Uint8Array(b,0,page);
        const data=new DataView(b,20);
        assert_equals(run[42],57);
        assert_true(fixed.detached);
        b.resize(2*page);
        assert_equals(m.grow(1),2);
        assert_equals(m.grow(0),3);
        assert_equals(m.buffer,b);
        assert_equals(run.length,3*page);
        assert_equals(first.length,page);
        assert_equals(data.byteLength,3*page-20);
        assert_equals(run[2*page],0);
        run[2*page]=17;
        const next=m.toFixedLengthBuffer();
        assert_true(b.detached);
        assert_equals(run.length,0);
        assert_equals(new Uint8Array(next)[2*page],17);
        assert_equals(m.grow(1),3);
        assert_true(next.detached);
    },"Private wrapper changes move bytes, growth updates tracking views");
    test(() => {
        const m = new WebAssembly.Memory({initial:1,maximum:4,shared:true});
        const old=m.buffer, a=m.toResizableBuffer();
        const tracking=new Uint8Array(a);
        const fixed=m.toFixedLengthBuffer();
        assert_true(Object.isFrozen(a));
        assert_equals(m.buffer,fixed);
        a.grow(2*page);
        const next=m.buffer;
        assert_not_equals(fixed,next);
        assert_equals(next.byteLength,2*page);
        assert_false(next.growable);
        assert_equals(fixed.byteLength,page);
        assert_equals(old.byteLength,page);
        const b=m.toResizableBuffer();
        assert_not_equals(a,b);
        assert_equals(m.grow(1),2);
        assert_equals(m.buffer,b);
        assert_equals(a.byteLength,3*page);
        gc();
        assert_equals(tracking.length,3*page);
        new Uint8Array(fixed)[3]=99;
        assert_equals(tracking[3],99);
        assert_throws_js(TypeError,()=>old.grow(3*page));
        a.grow(4*page);
        assert_equals(m.grow(0),4);
        assert_equals(b.byteLength,4*page);
    },"Earlier shared wrappers can grow the same storage, fixed wrappers keep their own lengths");
    test(() => {
        const m = new WebAssembly.Memory({initial:1});
        const first=m.buffer;
        assert_throws_js(TypeError,()=>m.toResizableBuffer());
        assert_equals(m.buffer,first);
        let called=false;
        assert_throws_js(TypeError,()=>first.resize({valueOf(){called=true;return page;}}));
        assert_false(called);
        const wide=new WebAssembly.Memory({address:"i64",initial:1n,maximum:262144n});
        const b=wide.toResizableBuffer();
        assert_equals(b.maxByteLength,262144*page);
        assert_throws_js(RangeError,()=>b.resize(1025*page));
        assert_equals(b.byteLength,page);
        assert_equals(wide.grow(0n),1n);
    },"Declared maximum, worker quota and receiver checks before conversion");
    test(() => {
        const m = new WebAssembly.Memory({initial:1,maximum:3});
        const b=m.toResizableBuffer();
        assert_throws_js(TypeError,()=>b.resize({valueOf(){m.toFixedLengthBuffer();return 2*page;}}));
        assert_true(b.detached);
        const r=m.toResizableBuffer();
        assert_equals(m.grow({valueOf(){r.resize(2*page);return 1;}}),2);
        assert_equals(m.buffer,r);
        assert_equals(r.byteLength,3*page);
        assert_throws_js(TypeError,()=>r.transferToFixedLength());
        assert_throws_dom("DataCloneError",()=>structuredClone(r,{transfer:[r]}));
        assert_false(r.detached);
    },"Resize conversion can detach a wrapper or change the page count");
    test(() => {
        const a=new ArrayBuffer(5,{maxByteLength:10});
        a.resize(2);
        assert_equals(a.byteLength,2);
        const Ctor=new WebAssembly.Memory({initial:0,maximum:0,shared:true}).buffer.constructor;
        const b=new Ctor(3,{maxByteLength:7});
        b.grow(5);
        assert_equals(b.byteLength,5);
    },"Ordinary buffers still resize by single bytes");
    "#;
    assert_eq!(
        run(vec![source.into()]),
        json!({"status":0,"count":5,"failures":[]})
    );
}

#[test]
fn web_idl_rejects_resizable_buffer_sources() {
    let source = r#"
    for(const b of [new ArrayBuffer(4,{maxByteLength:8}),
        new WebAssembly.Memory({initial:1,maximum:2}).toResizableBuffer()]){
        const n=b.byteLength;
        const bytes=new Uint8Array(b,0,2);
        Object.defineProperty(b,"resizable",{value:false});
        test(()=>{
            const d=new TextDecoder();
            let accessed=false;
            for(const v of [b,bytes,new DataView(b)]) {
                assert_throws_js(TypeError,()=>new Blob([v]));
                assert_throws_js(TypeError,()=>d.decode(v,{get stream(){accessed=true;}}));
            }
            assert_false(accessed);
            assert_throws_js(TypeError,()=>new TextEncoder().encodeInto("ab",bytes));
            assert_equals(bytes[0],0);
        },"Reject resizable backing before processing encoding options "+n);
        promise_test(async t=>{
            let control;
            const s = new ReadableStream({type:"bytes",start(c){control=c;}});
            assert_throws_js(TypeError,()=>control.enqueue(bytes));
            const r=s.getReader({mode:"byob"});
            await promise_rejects_js(t,TypeError,r.read(bytes));
            await r.cancel();
            assert_equals(b.byteLength,n);
            const decoder=new TextDecoderStream();
            const read=decoder.readable.getReader().read();
            const write=decoder.writable.getWriter().write(bytes);
            await promise_rejects_js(t,TypeError,write);
            await promise_rejects_js(t,TypeError,read);
        },"Reject resizable backing before a stream can transfer it "+n);
    }
    "#;
    assert_eq!(
        run(vec![source.into()]),
        json!({"status":0,"count":4,"failures":[]})
    );
}
