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
        dispatch(target, target, &object, false, None, &mut cx).unwrap();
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
