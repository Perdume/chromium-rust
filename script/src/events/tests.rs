use crate::Realm;
use boa_engine::Source;
use boa_engine::class::Class;
use serde_json::json;

fn verify(source: &str) {
    let mut page = Realm::new(&json!({"virtualTime":true,"nodes":[{"tagName":"BODY"}]})).unwrap();
    page.cx
        .eval(Source::from_bytes(
            "function check(ok){if(!ok) throw Error('check failed')}",
        ))
        .unwrap();
    if let Err(e) = page.cx.eval(Source::from_bytes(source)) {
        panic!("{e}");
    }
}

#[test]
fn propagation_identity_cleanup_and_redispatch() {
    verify(
        r#"
        const node = document.body;
        const payload={n:23};
        const e=new CustomEvent('test',{bubbles:true,cancelable:true,detail:payload});
        check(node instanceof EventTarget && window instanceof EventTarget && document instanceof EventTarget);
        check(e instanceof Event && e instanceof CustomEvent);
        let seen=[];
        window.addEventListener('test',function(value){
            seen.push(this===window && event===e && value===e && e.currentTarget===this && e.eventPhase===1);
        },true);
        node.addEventListener('test',function(value){
            e.initCustomEvent('other',false,false,0);
            seen.push(e.detail===payload && value===e && e.eventPhase===2);
            try {node.dispatchEvent(e);} catch(err) {
                seen.push(err instanceof DOMException && err.name==='InvalidStateError' && err.code===11);
            }
            e.returnValue=false;
        },{once:true});
        document.addEventListener('test',function(value){
            seen.push(e.composedPath().length===3 && e.target===node && value===e && e.eventPhase===3);
        });
        check(!node.dispatchEvent(e));
        check(e.defaultPrevented && e.currentTarget===null && e.target===node && e.eventPhase===0);
        check(e.composedPath().length===0 && window.event===undefined);
        check(seen.length===4 && seen.every(Boolean));
        check(!document.dispatchEvent(e) && e.target===document);
        const fresh=document.createEvent('Events');
        let code=0;
        try {node.dispatchEvent(fresh);} catch(err){code=err.code;}
        check(code===11);
    "#,
    );
}

#[test]
fn abort_removes_only_its_registration_before_onabort() {
    verify(
        r#"
        const ac=new AbortController();
        const signal=ac.signal;
        const et=new EventTarget();
        const f=()=>log+='x';
        const why={reason:42};
        let log='';
        et.addEventListener('t',f,{signal});
        et.removeEventListener('t',f);
        et.addEventListener('t',f);
        et.addEventListener('t',()=>log+='bad',{signal});
        signal.onabort=e=>{
            if (e.isTrusted && signal.aborted && signal.reason===why) log+='a';
            ac.abort('again');
            et.dispatchEvent(new Event('t'));
        };
        ac.abort(why);
        ac.abort();
        check(log==='ax' && signal instanceof EventTarget && signal instanceof AbortSignal);
        let reason;
        try {signal.throwIfAborted();} catch(e){reason=e;}
        check(reason===why);
        const failed=AbortSignal.abort();
        check(failed.aborted && failed.reason instanceof DOMException && failed.reason.name==='AbortError');
        check(failed.reason.message==='signal is aborted without reason');
        try {
            document.createElement('a b');
            check(false);
        } catch (e) {
            check(e.code === 5 && e.name === 'InvalidCharacterError');
            check(e.message === "Failed to execute 'createElement' on 'Document': The tag name provided ('a b') is not a valid name.");
            check(e.stack.startsWith(e.name + ': ' + e.message));
        }
    "#,
    );
}

#[test]
fn replacement_preserves_order_and_click_recursion_guard() {
    verify(
        r#"
        const b=document.createElement('button');
        const log=[];
        b.addEventListener('click',()=>log.push('before'));
        b.onclick=()=>log.push('old');
        b.addEventListener('click',()=>log.push('after'));
        b.onclick=e=>{if(!e.isTrusted) log.push('new'); b.click();};
        b.click();
        b.onclick=null;
        b.click();
        check(log.join()==='before,new,after,before,after');
    "#,
    );
}

#[test]
fn nested_events_restore_window_event_and_report_errors() {
    verify(
        r#"
        let seen='';
        const outer=new Event('outer');
        const inner=new Event('inner');
        const t=new EventTarget();
        t.addEventListener('outer',()=>{
            t.dispatchEvent(inner);
            if (event===outer) seen+='O';
        });
        t.addEventListener('inner',()=>{if (event===inner) seen+='I'; throw Error('oops');});
        window.onerror=(m,u,l,c,e)=>{if(e.message==='oops') seen+='E';};
        t.addEventListener('inner',()=>{if (event===inner) seen+='N';});
        t.dispatchEvent(outer);
        check(seen==='IENO' && window.event===undefined);
    "#,
    );
}

#[test]
#[ignore = "requires pinned Blink traversal from upstream/compare-events.sh"]
fn compare_event_paths() {
    use super::{Target, dispatch, event::Event, listen};
    use boa_engine::{JsValue, NativeFunction, js_string, object::FunctionObjectBuilder};
    #[derive(Default)]
    struct Log {
        entries: Vec<usize>,
        stop: usize,
        immediate: bool,
    }
    let mut cx = crate::timers::context(true).unwrap();
    super::install(&mut cx).unwrap();
    cx.insert_data(Log::default());
    let mut targets = vec![cx.global_object()];
    for _ in 0..16 {
        let node = super::dom::element("div", None, &mut cx);
        {
            let mut t = node.downcast_mut::<Target>().unwrap();
            t.parent = targets.last().cloned();
        }
        targets.push(node);
    }
    for (index, target) in targets.iter().enumerate() {
        for slot in 0..4 {
            let callback = FunctionObjectBuilder::new(
                cx.realm(),
                NativeFunction::from_copy_closure(move |_, args, cx| {
                    let e = args[0].as_object().unwrap();
                    let mut event = e.downcast_mut::<Event>().unwrap();
                    let log = cx.host_defined_mut().get_mut::<Log>().unwrap();
                    // Targets are stored starting at the window. Blink's fixture
                    // numbers them starting at the leaf.
                    let depth = event.path.len() - 1;
                    log.entries
                        .push((depth - index) * 16 + usize::from(event.phase) * 4 + slot);
                    if log.entries.len() == log.stop {
                        event.stopped = true;
                        event.immediate = log.immediate;
                    }
                    Ok(JsValue::undefined())
                }),
            )
            .build();
            listen(
                &target.clone().into(),
                &[
                    js_string!("probe").into(),
                    callback.into(),
                    (slot >= 2).into(),
                ],
                &mut cx,
                false,
            )
            .unwrap();
        }
    }
    let input = std::fs::read_to_string(std::env::var_os("BLINK_EVENT_VECTORS").unwrap()).unwrap();
    assert_eq!(input.lines().count(), 2496);
    for line in input.lines() {
        let mut fields = line.split_whitespace().map(|v| v.parse::<usize>().unwrap());
        let target = &targets[fields.next().unwrap()];
        let mut e = Event::new(js_string!("probe"), &cx);
        e.bubbles = fields.next().unwrap() != 0;
        let log = cx.host_defined_mut().get_mut::<Log>().unwrap();
        log.immediate = fields.next().unwrap() != 0;
        log.stop = fields.next().unwrap();
        log.entries.clear();
        let object = Event::from_data(e, &mut cx).unwrap();
        dispatch(target, target, &object, false, &mut cx).unwrap();
        assert_eq!(
            cx.get_data::<Log>().unwrap().entries,
            fields.collect::<Vec<_>>(),
            "{line}"
        );
    }
    println!("Blink matched 2496 event dispatch sequences");
}

#[test]
fn detached_subtrees_keep_identity_but_update_queries_and_collections() {
    verify(
        r#"
        const box = document.body;
        const p = document.createElement("div");
        const a = document.createElement("a");
        const b = document.createElement("a");
        a.id=b.id="same";
        const live = box.getElementsByTagName("a");
        const kids = p.children;
        const text=new Text("middle");
        box.append(p);
        p.append(a,text,b);
        const frozen = box.querySelectorAll("a");
        check(frozen instanceof NodeList && live instanceof HTMLCollection);
        check(document.getElementById("same")===a && live.length===2);
        p.insertBefore(b,a);
        check(document.getElementById("same")===b && kids[0]===b && frozen[0]===a);
        check(text.nodeValue==="middle" && p.textContent==="middle");
        let hit=0;
        a.addEventListener("ping",()=>hit++);
        p.remove();
        check(!a.isConnected && p.contains(a) && !document.contains(a));
        check(live.length===0 && kids.length===2 && frozen.length===2);
        const copy=p.cloneNode(true);
        box.append(copy,p);
        copy.lastElementChild.dispatchEvent(new Event("ping"));
        a.dispatchEvent(new Event("ping"));
        check(hit===1 && live.length===4);
        check(a.ownerDocument===document && a.getRootNode()===document);
        p.textContent="end";
        check(!a.parentNode && !text.parentNode && text.data==="middle");
        check(live.length===2 && kids.length===0 && p.textContent==="end");
    "#,
    );
}

#[test]
fn failed_insertion_preserves_fragment_order_and_parents() {
    verify(
        r#"
        const a=document.createElement('a'), b=document.createElement('b');
        const f=new DocumentFragment();
        f.append(a, b);
        a.append("keep");
        try { a.insertBefore(f, b); check(false); }
        catch(e){ check(e.name==="HierarchyRequestError" && e.code===3); }
        check(a.parentNode===f && b.parentNode===f && a.nextSibling===b);
        try { document.body.insertBefore(f, b); check(false); }
        catch(e){ check(e.name==="NotFoundError" && e.code===8); }
        check(f.firstChild===a && f.lastChild===b && f.textContent==="keep");
        document.body.append(f);
        check(f.childNodes.length===0 && document.body.firstChild===a);
    "#,
    );
}

#[test]
fn observer_reentrancy_microtask_order_and_transient_registrations() {
    let mut page = Realm::new(&json!({"virtualTime":true,"nodes":[{"tagName":"BODY"}]})).unwrap();
    page.cx
        .eval(Source::from_bytes(
            r#"
        const parentEl=document.body, leaf=document.createElement('a');
        parentEl.append(leaf);
        const order=[];
        const a=new MutationObserver(records=>{
            order.push("a"+records.length);
            if(order.length===2)parentEl.id="second";
        });
        const b=new MutationObserver(records=>order.push("b"+records.length));
        b.observe(parentEl,{attributes:true,subtree:true});
        a.observe(parentEl,{attributeOldValue:true,subtree:true});
        Promise.resolve().then(()=>order.push("before"));
        leaf.remove();
        leaf.id="removed";
        queueMicrotask(()=>order.push("after"));
    "#,
        ))
        .unwrap();
    page.cx.run_jobs().unwrap();
    let state = page
        .cx
        .eval(Source::from_bytes(
            r#"
        leaf.id="later";
        order.join(",")+"/"+a.takeRecords().length+"/"+b.takeRecords().length
    "#,
        ))
        .unwrap();
    assert_eq!(state.as_string().unwrap(), "before,a1,b2,after,a1/0/0");
}

#[test]
fn range_boundaries_track_utf16_splits_and_rejoins() {
    verify(
        r#"
        const body=document.body;
        body.innerHTML="<b>A😀B</b><em>XYZ</em>";
        const r=document.createRange(), first=body.firstChild.firstChild;
        r.setStart(first,1);
        r.setEnd(first,4);
        const tail=first.splitText(3);
        check(r.startContainer===first && r.endContainer===tail && r.endOffset===1);
        check(r.toString()==='😀B');
        body.normalize();
        check(r.endContainer===first && r.endOffset===4);
        r.setEnd(body.lastChild.firstChild,2);
        const clone=r.cloneContents();
        check(clone.firstChild.outerHTML==='<b>😀B</b>' && clone.lastChild.outerHTML==='<em>XY</em>');
        const fragment=r.extractContents();
        check(fragment.textContent==='😀BXY' && body.innerHTML==='<b>A</b><em>Z</em>');
        check(r.collapsed && r.startContainer===body && r.startOffset===1);
        r.insertNode(fragment);
        check(body.textContent==='A😀BXYZ' && r.toString()==='😀BXY');
    "#,
    );
}

#[test]
fn template_cloning_table_context_and_inert_script() {
    verify(
        r#"
        const template=document.createElement('template');
        template.innerHTML='<b class="first">A &amp; B</b><script>throw Error("inert")<\/script>';
        check(template.childNodes.length===0 && template.content.children.length===2);
        const clone=template.cloneNode(true);
        check(clone.content!==template.content && clone.content.firstChild.textContent==='A & B');
        document.body.append(clone.content);
        check(document.body.querySelector('b.first')!==null && !clone.content.firstChild);
        const table=document.createElement('table');
        table.innerHTML='<tr><td>x</td></tr>';
        check(table.innerHTML==='<tbody><tr><td>x</td></tr></tbody>');
        const old=table.firstChild;
        old.outerHTML='<tbody><tr><td>y</td></tr></tbody>';
        check(old.parentNode===null && table.textContent==='y');
    "#,
    );
}

#[test]
fn class_tokens_namespace_filters_and_detached_attribute_nodes() {
    verify(
        r#"
        const e=document.createElement("p"), list=e.classList;
        const obs=new MutationObserver(()=>{});
        obs.observe(e,{attributeFilter:["class"],attributeOldValue:true});
        e.className="a b";
        const first=e.attributes[0];
        list.replace("a","b");
        check(e.className==="b" && list.contains("b"));
        try{list.add("ok","bad token"); check(false)}
        catch(err){check(err.name==="InvalidCharacterError")}
        check(!list.contains("ok"));
        e.setAttributeNS("urn:demo","x:class","ns");
        check(e.getAttributeNS("urn:demo","class")==="ns");
        e.removeAttribute("class");
        check(first.ownerElement===null && first.value==="b");
        first.value="detached";
        check(!e.hasAttribute("class"));
        const records=obs.takeRecords();
        check(records.length===3 && records[1].oldValue==="a b" && records[2].oldValue==="b");
    "#,
    );
}

#[test]
fn error_event_dictionary_and_special_window_handler() {
    verify(
        r#"
        let init=[], value={};
        let e=new ErrorEvent('error',new Proxy({cancelable:true,error:value,message:123,filename:null,lineno:-1,colno:5.9},{
            get:(obj,k)=>{init.push(k);return obj[k]}
        }));
        check(e instanceof ErrorEvent && e instanceof Event && !e.isTrusted);
        check(init.join()==='bubbles,cancelable,composed,colno,error,filename,lineno,message');
        check(e.error===value && e.message==='123' && e.filename==='null' && e.lineno===4294967295 && e.colno===5);
        check(Object.prototype.toString.call(e)==='[object ErrorEvent]');
        check(!Object.hasOwn(e,'error') && !Object.getOwnPropertyDescriptor(ErrorEvent.prototype,'error').set);
        check(new ErrorEvent('x').error===undefined);
        check(new ErrorEvent('x',{error:null}).error===null);
        let received;
        window.onerror=(...args)=>{received=args;return true};
        check(!dispatchEvent(e) && e.defaultPrevented);
        check(received.length===5 && received[0]==='123' && received[4]===value);
        const ordinary=new Event('error',{cancelable:true});
        check(dispatchEvent(ordinary) && received.length===1 && received[0]===ordinary);
        const x=document.createElement('script');
        x.onerror=(...args)=>{received=args;return false};
        const dom=new ErrorEvent('error',{cancelable:true});
        check(!x.dispatchEvent(dom) && received.length===1 && received[0]===dom);
        document.body.append(x);
        let first;
        x.onerror=(...args)=>{first=args};
        const bubbling=new ErrorEvent("error",{bubbles:true,cancelable:true,error:value});
        check(!x.dispatchEvent(bubbling) && first.length===1 && first[0]===bubbling);
        check(received.length===5 && received[4]===value);
    "#,
    );
}

#[test]
fn reporting_preserves_values_without_executing_user_code() {
    verify(
        r#"
        const delivered=[];
        let read=false;
        const obj={get name(){read=true},get message(){read=true},toString(){read=true}};
        const err=new TypeError("sample");
        window.onerror=(m,f,l,c,e)=>{delivered.push([m,e]);reportError('nested');return true};
        reportError(err);
        reportError(obj);
        Object.defineProperty(err,'message',{get(){read=true}});
        reportError(err);
        check(delivered.length===3 && delivered[0][0]==='Uncaught TypeError: sample');
        check(delivered[1][1]===obj && delivered[2][1]===err && !read);
    "#,
    );
}
