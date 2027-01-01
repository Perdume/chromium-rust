use super::file_api::{fixture, run};
use serde_json::json;

#[test]
fn clone_internal_slots_and_cycles() {
    let source = r#"
    test(()=>{
        const e=new Error("old");
        e.cause=e;
        e.stack="saved";
        Object.defineProperty(e,"name",{get(){e.message="new";e.cause=3;return "TypeError";}});
        const c=structuredClone([e,e]);
        assert_equals(c[0],c[1]);
        assert_true(c[0] instanceof TypeError);
        assert_equals(c[0].message,"old");
        assert_equals(c[0].stack,"saved");
        assert_equals(c[0].cause,c[0]);
        assert_false(Object.prototype.propertyIsEnumerable.call(c[0],"cause"));
    },"Error data snapshots precede reading name, cause can point back to the Error");
    test(()=>{
        const e=new SyntaxError();
        Object.defineProperty(e,"cause",{get(){throw Error("getter");}});
        const c=structuredClone(e);
        assert_false(Object.hasOwn(c,"cause"));
        const bad=new Error("bad",{cause:Symbol()});
        assert_throws_dom("DataCloneError",()=>structuredClone(bad));
    },"Accessor causes are skipped and uncloneable data causes rejected");
    test(()=>{
        const r=/xy/gi;
        r.lastIndex=6;
        for(const name of ["source","flags","global","ignoreCase"])
            Object.defineProperty(r,name,{get(){throw Error(name);}});
        const n=new Number(-0);
        n.valueOf=()=>{throw Error("valueOf");};
        const c=structuredClone([r,n,n]);
        assert_equals(c[0].source,"xy");
        assert_equals(c[0].flags,"gi");
        assert_equals(c[0].lastIndex,0);
        assert_equals(c[1],c[2]);
        assert_true(Object.is(c[1].valueOf(),-0));
    },"RegExp and boxed primitive copies use their internal slots");
    for(const transfer of [false,true]){
        test(()=>{
            const a=new ArrayBuffer(8,{maxByteLength:24});
            const ta=new Uint16Array(a,2);
            const fixed=new Uint16Array(a,2,3);
            const dv=new DataView(a,1);
            const fd=new DataView(a,1,7);
            const c=structuredClone({ta,fixed,dv,fd,a},{transfer:transfer?[a]:[]});
            assert_equals(a.detached,transfer);
            assert_equals(c.ta.buffer,c.a);
            assert_equals(c.dv.buffer,c.a);
            c.a.resize(13);
            assert_equals(c.ta.length,5);
            assert_equals(c.fixed.length,3);
            assert_equals(c.dv.byteLength,12);
            assert_equals(c.fd.byteLength,7);
            c.ta[0]=255;
            assert_equals(c.fixed[0],255);
        },"Views preserve aliasing, offsets and length tracking with transfer="+transfer);
    }
    test(()=>{
        const a=new ArrayBuffer(8,{maxByteLength:24});
        const c=structuredClone({a,get last(){a.resize(12);new Uint8Array(a)[11]=32;return true;}},{transfer:[a]});
        assert_true(a.detached);
        assert_equals(c.a.byteLength,12);
        assert_equals(new Uint8Array(c.a)[11],32);
    },"A transfer takes final bytes after a getter grows the buffer");
    test(()=>{
        const m=new WebAssembly.Memory({initial:1,maximum:2});
        const original=m.toResizableBuffer();
        const copy=structuredClone(original);
        assert_true(copy.resizable);
        assert_equals(copy.maxByteLength,131072);
        copy.resize(5);
        assert_equals(copy.transfer().byteLength,5);
        assert_equals(original.byteLength,65536);
    },"Ordinary copies do not inherit the memory's growth and transfer constraints");
    "#;
    assert_eq!(
        run(vec![source.into()]),
        json!({"status":0,"count":7,"failures":[]})
    );
}

#[test]
fn ordered_collections_snapshot_before_getters() {
    let source = r#"
    test(()=>{
        const order=[];
        const m=new Map();
        const s=new Set([m]);
        const a={get x(){order.push("key");m.clear();m.set(5,9);gc();return 3;}};
        const b={get y(){order.push("value");return a;}};
        m.set(a,b).set(m,s).set("self",m);
        const c=structuredClone(m);
        assert_array_equals(order,["key","value"]);
        const keys=[...c.keys()];
        assert_equals(keys.length,3);
        assert_equals(keys[0].x,3);
        assert_equals(c.get(keys[0]).y,keys[0]);
        assert_equals(keys[1],c);
        assert_true(c.get(c).has(c));
        assert_equals(c.get("self"),c);
        assert_false(c.has(5));
    },"Map getter order, aliases, collection cycles and mutation");
    test(()=>{
        const set=new Set();
        const first={get x(){set.delete(3);set.add(4);return set;}};
        set.add(first).add(3).add(set);
        set[Symbol.iterator]=()=>{throw Error("overridden iterator");};
        const copy=structuredClone(set);
        const values=[...copy];
        assert_equals(values[0].x,copy);
        assert_equals(values[1],3);
        assert_equals(values[2],copy);
        assert_throws_dom("DataCloneError",()=>structuredClone(new Set([Symbol()])));
        assert_throws_dom("DataCloneError",()=>structuredClone(new Map([[()=>1,2]])));
    },"Set iteration uses internal slots and snapshots before visiting children");
    promise_test(async()=>{
        const {port1,port2}=new MessageChannel();
        const received=new Promise(resolve=>port2.onmessage=e=>resolve(e.data));
        const set=new Set([1]);
        port1.postMessage(new Map([[set,set]]));
        set.add(2);
        const [[k,v]]=await received;
        assert_equals(k,v);
        assert_array_equals([...v],[1]);
    },"MessagePort shares the same serializer");
    "#;
    assert_eq!(
        run(vec![source.into()]),
        json!({"status":0,"count":3,"failures":[]})
    );
}

#[test]
fn upstream_structured_clone() {
    // The 39 failures are actual WPT failures. Track their dependencies
    // separately so a new serialization error cannot replace a known gap.
    let report = fixture(
        "html/webappapis/structured-clone/structured-clone.any.js",
        "",
    );
    assert_eq!(report["status"], 0);
    assert_eq!(report["count"], 152);
    let mut missing = [0; 6];
    for item in report["failures"].as_array().unwrap() {
        let name = item[0].as_str().unwrap();
        let reason = item[1].as_str().unwrap();
        let which = if reason.contains("Response is not defined")
            && (name.contains("Blob")
                || name == "File basic"
                || name == "Serializing a non-serializable platform object fails")
        {
            0
        } else if reason.contains("FileList is not defined") && name.contains("FileList") {
            1
        } else if reason.contains("not a callable function")
            && (name.contains("ImageData") || name.contains("ImageBitmap"))
        {
            2
        } else if reason.contains("createImageBitmap is not defined")
            && name.contains("ImageBitmap")
        {
            3
        } else if reason.contains("OffscreenCanvas is not defined")
            && matches!(name, "ImageBitmap" | "OffscreenCanvas")
        {
            4
        } else if reason == "ReadableStream isn't transferable"
            && name.starts_with("A subclass instance")
        {
            5
        } else {
            panic!("Unexpected structured clone failure {item}")
        };
        missing[which] += 1;
    }
    assert_eq!(missing, [21, 3, 9, 3, 2, 1]);
}
