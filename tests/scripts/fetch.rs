use super::file_api::{fixture, passing, run};
use serde_json::json;

#[test]
fn upstream_headers() {
    passing(
        &[
            ("fetch/api/headers/headers-basic.any.js", 23),
            ("fetch/api/headers/headers-casing.any.js", 4),
            ("fetch/api/headers/headers-combine.any.js", 6),
            ("fetch/api/headers/headers-errors.any.js", 18),
            ("fetch/api/headers/headers-normalize.any.js", 3),
            ("fetch/api/headers/headers-record.any.js", 13),
            ("fetch/api/headers/headers-structure.any.js", 8),
            ("fetch/api/headers/header-setcookie.any.js", 24),
        ],
        99,
    );
}

#[test]
fn header_reentry_and_iteration() {
    let source = r#"
    test(()=>{
        const h=new Headers({Z:"end",a:"first"}), seen=[], self={};
        h.forEach(function(v,k,o){
            assert_equals(this,self);
            assert_equals(o,h);
            seen.push(k+":"+v);
            if(k==="a"){o.set("B","middle");o.delete("z");}
        },self);
        assert_array_equals(seen,["a:first","b:middle"]);
        const it=h.keys();
        assert_equals(it.next().value,"a");
        h.append("A","later");
        h.delete("B");
        assert_true(it.next().done);
        h.set("c","after");
        assert_true(it.next().done);
        assert_equals(h.get("A"),"first, later");
    },"Live sorted sequence and exhausted cursor");
    test(()=>{
        const h=new Headers(), it=h.entries(), p=new URLSearchParams().entries();
        assert_equals(h.entries,h[Symbol.iterator]);
        assert_throws_js(TypeError,()=>it.next.call(p));
        assert_throws_js(TypeError,()=>p.next.call(it));
        assert_throws_js(TypeError,()=>h.append.call(new FormData(),"x","y"));
        assert_throws_dom("DataCloneError",()=>structuredClone(h));
    },"Brands remain distinct");
    test(()=>{
        const h=new Headers();
        const v={toString(){h.append("x","side");return "result"}};
        assert_throws_js(TypeError,()=>h.append("bad name",v));
        h.append("x",v);
        assert_equals(h.get("x"),"side, side, result");
        assert_throws_js(TypeError,()=>h.append("x","\ud800"));
        assert_throws_js(TypeError,()=>new Headers([["x","\u0100"]]));
        assert_throws_js(TypeError,()=>h.set("x","a\r\nb"));
        assert_equals(h.get("x"),"side, side, result");
    },"ByteString coercion precedes HTTP validation");
    "#;
    assert_eq!(
        run(vec![source.into()]),
        json!({"status":0,"count":3,"failures":[]})
    );
}

#[test]
fn upstream_responses() {
    passing(
        &[
            ("fetch/api/response/response-consume-stream.any.js", 15),
            ("fetch/api/response/response-error.any.js", 10),
            ("fetch/api/response/response-from-stream.any.js", 3),
            ("fetch/api/response/response-init-001.any.js", 9),
            ("fetch/api/response/response-init-002.any.js", 8),
            ("fetch/api/response/response-init-contenttype.any.js", 18),
            ("fetch/api/response/response-static-error.any.js", 2),
            ("fetch/api/response/response-static-json.any.js", 16),
            ("fetch/api/response/response-static-redirect.any.js", 11),
            ("fetch/api/response/response-stream-bad-chunk.any.js", 6),
            ("fetch/api/response/response-stream-disturbed-6.any.js", 5),
            (
                "fetch/api/response/response-stream-disturbed-by-pipe.any.js",
                2,
            ),
            (
                "fetch/api/response/response-stream-with-broken-then.any.js",
                6,
            ),
        ],
        111,
    );
}

#[test]
fn response_chromium_baselines() {
    // Blink rejects a failed body read with TypeError and emits a closing
    // multipart delimiter even for an empty FormData. WPT expects otherwise.
    for (name, baseline) in [
        (
            "consume-empty",
            include_str!(
                "../../script/tests/upstream/fetch/api/response/response-consume-empty.any-expected.txt"
            ),
        ),
        (
            "error-from-stream",
            include_str!(
                "../../script/tests/upstream/fetch/api/response/response-error-from-stream.any-expected.txt"
            ),
        ),
    ] {
        let result = fixture(&format!("fetch/api/response/response-{name}.any.js"), "");
        super::events::check_result_baseline(&result, 14, baseline);
    }
}

#[test]
fn response_network_gaps() {
    // These files cover both constructed responses and actual network loads.
    // Require every local subtest to pass, and track the missing fetch calls.
    for (name, count, missing) in [
        ("cancel-stream", 7, 4),
        ("clone", 21, 2),
        ("stream-disturbed-1", 12, 4),
        ("stream-disturbed-2", 12, 4),
        ("stream-disturbed-3", 12, 4),
        ("stream-disturbed-4", 12, 4),
        ("stream-disturbed-5", 12, 4),
    ] {
        let result = fixture(&format!("fetch/api/response/response-{name}.any.js"), "");
        assert_eq!(result["status"], 0, "{name}");
        assert_eq!(result["count"], count, "{name}");
        let failures = result["failures"].as_array().unwrap();
        assert_eq!(failures.len(), missing, "{result}");
        for f in failures {
            assert!(
                f[1].as_str().unwrap().contains("fetch is not defined"),
                "{f}"
            );
            if name.starts_with("stream-") {
                assert!(
                    f[0].as_str().unwrap().ends_with("(body source: fetch)"),
                    "{f}"
                )
            }
        }
    }
}

#[test]
fn response_data_boundaries() {
    let source = r#"
    promise_test(async()=>{
        const input=new Uint8Array([1,2,3,4]);
        const r=new Response(input.subarray(1,3),{headers:{"Set-Cookie":"a=b","set-cookie2":"c=d","X-Tag":"a"}});
        input.fill(99);
        assert_equals(r.headers.get("set-cookie"),null);
        assert_equals(r.headers.get("set-cookie2"),null);
        const c=r.clone();
        c.headers.set("x-tag","b");
        assert_equals(r.headers.get("x-tag"),"a");
        assert_equals(c.headers.get("x-tag"),"b");
        assert_array_equals(await c.bytes(),[2,3]);
        assert_false(r.bodyUsed);
        assert_array_equals(await r.bytes(),[2,3]);
    },"Buffer snapshot and independent response header lists");
    promise_test(async()=>{
        const shared=new SharedArrayBuffer(5);
        new Uint8Array(shared).set([8,1,2,3,9]);
        const r=new Response(new Uint8Array(shared,1,3));
        const d=new Response(new DataView(shared,2,2));
        new Uint8Array(shared).fill(0);
        assert_array_equals(await r.bytes(),[1,2,3]);
        assert_array_equals(await d.bytes(),[2,3]);
        const growable=new SharedArrayBuffer(5,{maxByteLength:10});
        Object.defineProperty(growable,"growable",{value:false});
        assert_throws_js(TypeError,()=>new Response(new Uint8Array(growable)));
        assert_throws_js(TypeError,()=>new Blob([new Uint8Array(shared)]));
    },"Response snapshots only the selected fixed shared range");
    promise_test(async()=>{
        const f=new FormData();
        f.append("key","하나\n둘");
        f.append("key","나");
        f.append("f",new Blob([new Uint8Array([0,255,42])],{type:"application/data"}),"점;선.bin");
        const r=new Response(f);
        f.delete("key");
        const copy=await r.formData();
        assert_array_equals(copy.getAll("key"),["하나\r\n둘","나"]);
        const file=copy.get("f");
        assert_equals(file.name,"점;선.bin");
        assert_equals(file.type,"application/data");
        assert_array_equals(await file.bytes(),[0,255,42]);
        const params=await new Response(new URLSearchParams("a=one+two&a=%26")).formData();
        assert_array_equals(params.getAll("a"),["one two","&"]);
    },"Multipart File and duplicate URL-encoded fields");
    promise_test(async()=>{
        const input=new ReadableStream({start(c){
            c.enqueue(new Uint8Array([239,187]));
            c.enqueue(new Uint8Array([191,234,176]));
            c.enqueue(new Uint8Array([128,65]));
            c.close();
        }});
        const r=new Response(input,{headers:{"Content-Type":"text/plain;charset=iso-8859-1"}});
        const output=r.textStream();
        assert_true(r.bodyUsed);
        assert_throws_js(TypeError,()=>r.textStream());
        let s="";
        for await(const text of output) s+=text;
        assert_equals(s,"가A");
        assert_true((await new Response().textStream().getReader().read()).done);
    },"Incremental UTF-8 decoding, split BOM and split code point");
    promise_test(async()=>{
        const {parse,stringify}=JSON;
        const r=Response.json({answer:42});
        let answer;
        try {
            JSON.parse=JSON.stringify=()=>{throw Error("script override")};
            answer=(await Response.json(await r.json()).json()).answer;
        } finally {JSON.parse=parse;JSON.stringify=stringify;}
        assert_equals(answer,42);
    },"Uses the built-in JSON operations");
    test(()=>{
        for(const b of [new ArrayBuffer(8,{maxByteLength:16}),new Uint8Array(new ArrayBuffer(8,{maxByteLength:16}))]){
            assert_throws_js(TypeError,()=>new Response(b));
        }
        const log=[];
        new Response({toString(){log.push("body");return "ok"}},{
            get headers(){log.push("headers");return {}},
            get status(){log.push("status");return 65536+201},
            get statusText(){log.push("text");return "Created"}
        });
        assert_array_equals(log,["headers","status","text","body"]);
    },"ResponseInit conversion order and non-resizable body requirement");
    "#;
    assert_eq!(
        run(vec![source.into()]),
        json!({"status":0,"count":6,"failures":[]})
    );
}

#[test]
fn response_example_uses_latest_selection() {
    let html = include_str!("../../examples/response.html").replace(
        "</html>",
        r#"<script>
        document.getElementById("sea").click();
        document.getElementById("sun").click();
    </script></html>"#,
    );
    let text = super::parser::run("response", &html);
    assert!(
        text.contains("03 / 03 노을 #AC4832")
            && text.contains("200 / application/json")
            && text.contains("두 본문 읽기 완료"),
        "{text}"
    );
}
