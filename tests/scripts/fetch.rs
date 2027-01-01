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
        ],
        75,
    );
    assert_eq!(
        fixture("fetch/api/headers/header-setcookie.any.js", ""),
        json!({"status":0,"count":24,"failures":[["Set-Cookie is a forbidden response header","Response is not defined"]]})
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
