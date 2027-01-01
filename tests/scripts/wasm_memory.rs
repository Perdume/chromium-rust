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
        ],
        52,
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
