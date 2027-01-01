use super::file_api::{fixture, passing, run};
use serde_json::json;

#[test]
fn upstream_requests() {
    passing(
        &[
            ("fetch/api/request/forbidden-method.any.js", 6),
            (
                "fetch/api/request/request-clone-readable-stream-body.any.js",
                1,
            ),
            (
                "fetch/api/request/request-constructor-init-body-override.any.js",
                2,
            ),
            ("fetch/api/request/request-consume.any.js", 45),
            ("fetch/api/request/request-init-002.any.js", 8),
            ("fetch/api/request/request-init-contenttype.any.js", 18),
            ("fetch/api/request/request-init-stream.any.js", 23),
            ("fetch/api/request/request-keepalive.any.js", 2),
            ("fetch/api/request/request-structure.any.js", 24),
            ("fetch/api/headers/headers-forbidden-override.any.js", 90),
        ],
        219,
    );
}

#[test]
fn request_chromium_baselines() {
    for (name, count) in [
        ("consume-empty", 14),
        ("disturbed", 9),
        ("error", 22),
        ("headers", 61),
    ] {
        let path = format!("fetch/api/request/request-{name}.any");
        let expected =
            std::fs::read_to_string(format!("script/tests/upstream/{path}-expected.txt")).unwrap();
        super::events::check_result_baseline(&fixture(&format!("{path}.js"), ""), count, &expected);
    }
}

#[test]
fn request_network_gaps() {
    for (path, missing) in [
        ("fetch/api/headers/headers-no-cors.any.js", 1),
        ("fetch/api/request/request-init-priority.any.js", 4),
    ] {
        let result = fixture(path, "");
        assert_eq!(result["status"], 0);
        assert_eq!(result["count"], 8);
        let failures = result["failures"].as_array().unwrap();
        assert_eq!(failures.len(), missing, "{result}");
        for failure in failures {
            assert_eq!(failure[1], "fetch is not defined");
            assert!(
                failure[0] == "Loading data…"
                    || failure[0].as_str().unwrap().starts_with("fetch()")
            );
        }
    }
}

#[test]
fn request_construction() {
    let source = r#"
    test(()=>{
        const url="https://test.example/path?a=1#b";
        const req=new Request(url,{method:"pOsT",cache:"no-store",redirect:"manual",credentials:"include",integrity:"x",referrerPolicy:"origin"});
        assert_equals(req.url,url);
        assert_equals(req.method,"POST");
        assert_equals(new Request(url,{method:"patch"}).method,"patch");
        assert_equals(req.clone().referrerPolicy,"origin");
        const copy=new Request(req,{keepalive:true});
        assert_equals(copy.referrerPolicy,"");
        assert_equals(copy.referrer,"about:client");
        assert_equals(copy.cache,"no-store");
        assert_equals(copy.credentials,"include");
        assert_equals(copy.redirect,"manual");
        assert_equals(copy.integrity,"x");
        assert_equals(copy.keepalive,true);
        assert_throws_dom("DataCloneError",()=>structuredClone(copy));
    },"Request inheritance and referrer reset");
    test(()=>{
        const log=[];
        const init=new Proxy({method:"GET",credentials:"omit"},{get(t,k){log.push(k);return t[k]}});
        new Request({toString(){log.push("url");return "https://test.example"}},init);
        assert_array_equals(log,["url","body","cache","credentials","duplex","headers","integrity","keepalive","method","mode","priority","redirect","referrer","referrerPolicy","signal","targetAddressSpace"]);
        const sentinel={};
        assert_throws_exactly(sentinel,()=>new Request("http://:",{get method(){throw sentinel;}}));
    },"Web IDL conversions precede URL validation");
    test(()=>{
        const controller=new AbortController(), log=[];
        const r=new Request("https://test.example",{signal:controller.signal});
        const c=r.clone();
        const independent=new Request(c,{signal:null});
        const reason={detail:"stopped"};
        assert_not_equals(c.signal,r.signal);
        controller.signal.onabort=()=>{
            log.push("source");
            assert_true(c.signal.aborted);
            assert_equals(r.signal.reason,reason);
        };
        r.signal.addEventListener("abort",()=>log.push("request"));
        c.signal.onabort=()=>log.push("copy");
        r.clone().signal.addEventListener("abort",()=>log.push("listener"));
        gc();
        controller.abort(reason);
        controller.abort("ignored");
        assert_array_equals(log,["source","request","copy","listener"]);
        assert_false(independent.signal.aborted);
        assert_equals(new Request(c).signal.reason,reason);
        assert_throws_exactly(reason,()=>c.signal.throwIfAborted());
    },"Abort propagation, registration lifetime and event order");
    promise_test(async t=>{
        const input=new Request("https://test.example",{method:"POST",body:"가나다"});
        assert_throws_js(TypeError,()=>new Request(input,{method:"HEAD"}));
        assert_false(input.bodyUsed);
        const copy=input.clone();
        const next=new Request(input);
        assert_true(input.body.locked);
        assert_true(input.bodyUsed);
        assert_false(next.bodyUsed);
        await promise_rejects_js(t,TypeError,input.text());
        assert_equals(await next.text(),"가나다");
        assert_equals(await copy.text(),"가나다");
    },"Failed construction is atomic and successful construction consumes the source");
    test(()=>{
        const h=new Request("about:blank",{mode:"no-cors"}).headers;
        h.set("Accept","\xff".repeat(128));
        h.append("accept","x");
        assert_equals(h.get("accept"),"\xff".repeat(128));
        h.set("accept","x".repeat(129));
        assert_equals(h.get("accept"),"\xff".repeat(128));
        const guarded=new Request("about:blank").headers;
        guarded.set("X-HTTP-Method",'"ignored,TRACE,value"');
        guarded.set("X-HTTP-Method","GET, track, POST");
        assert_equals(guarded.get("X-HTTP-Method"),'"ignored,TRACE,value"');
    },"Byte lengths and quoted override lists");
    "#;
    assert_eq!(
        run(vec![source.into()]),
        json!({"status":0,"count":5,"failures":[]})
    );
}

#[test]
fn rejected_no_cors_values() {
    // Exercise the upstream input file directly while fetch() is unavailable.
    let data = include_str!(
        "../../script/tests/upstream/fetch/api/cors/resources/not-cors-safelisted.json"
    );
    let source = format!(
        r#"test(()=>{{
        for(const [name,value] of {data}){{
            const h=new Request("about:blank",{{mode:"no-cors"}}).headers;
            h.append(name,value);
            assert_false(h.has(name),name);
            h.set(name,value);
            assert_false(h.has(name),name);
        }}
    }},"No-CORS value vector");"#
    );
    assert_eq!(
        run(vec![source]),
        json!({"status":0,"count":1,"failures":[]})
    );
}
