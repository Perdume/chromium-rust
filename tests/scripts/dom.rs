// Unmodified Chromium WPT fixtures and associated JS helpers.
use super::events::run_wpt;
#[test]
fn upstream_dom_nodes() {
    let cases: &[(&str, usize)] = &[
        ("ChildNode-after.html", 45),
        ("ChildNode-before.html", 45),
        ("ChildNode-replaceWith.html", 33),
        ("DocumentFragment-constructor.html", 2),
        (
            "DocumentFragment-querySelectorAll-after-modification.html",
            1,
        ),
        ("Element-remove.html", 4),
        ("Node-childNodes-cache-2.html", 1),
        ("Node-childNodes-cache.html", 1),
        ("Node-childNodes.html", 6),
        ("Node-insertBefore.html", 40),
        ("Node-parentElement.html", 12),
        ("Node-replaceChild.html", 29),
        ("Node-textContent.html", 81),
        ("NonDocumentTypeChildNode-sibling-element.html", 6),
        ("ParentNode-append.html", 25),
        ("ParentNode-children.html", 1),
        ("ParentNode-prepend.html", 22),
        ("ParentNode-properties.html", 12),
        ("ParentNode-querySelector-argument-stringification.html", 3),
        ("DocumentFragment-getElementById.html", 5),
        ("MutationObserver-attributes.html", 42),
        ("MutationObserver-callback-arguments.html", 1),
        ("MutationObserver-callback-tricky.html", 2),
        ("MutationObserver-characterData.html", 23),
        ("MutationObserver-childList.html", 40),
        ("MutationObserver-disconnect.html", 2),
        ("MutationObserver-document.html", 4),
        ("MutationObserver-inner-outer.html", 3),
        ("MutationObserver-overlapping-registrations.html", 3),
        ("MutationObserver-sanity.html", 16),
        ("MutationObserver-takeRecords.html", 3),
        ("MutationObserver-textContent.html", 4),
        ("ParentNode-querySelector-attribute-change.html", 7),
        ("ParentNode-querySelector-class-change.html", 6),
        ("ParentNode-querySelector-dupe-id.html", 2),
        ("ParentNode-querySelectorAll-removed-elements.html", 1),
        ("ParentNode-replaceChildren.html", 31),
    ];
    run_wpt(
        "dom-nodes",
        cases,
        &[
            "mutationobservers.js",
            "ChildNode-remove.js",
            "pre-insertion-validation-hierarchy.js",
            "pre-insertion-validation-notfound.js",
        ],
        564,
    );
}

#[test]
fn class_wpt() {
    run_wpt(
        "dom-classes",
        &[
            ("Element-classlist.html", 1420),
            ("Element-getElementsByClassName.html", 3),
            ("Document-getElementsByClassName.html", 1),
            ("getElementsByClassName-empty-set.html", 3),
            ("getElementsByClassName-whitespace-class-names.html", 26),
        ],
        &[],
        1453,
    );
}

#[test]
fn class_live_tokens_and_collections() {
    let result = super::file_api::run(vec![r#"
    test(()=>{
        const el=document.createElement("span"), list=el.classList;
        el.className="a a b";
        assert_true(list instanceof DOMTokenList);
        assert_equals(Object.prototype.toString.call(list),"[object DOMTokenList]");
        assert_equals(list[Symbol.iterator],list.values);
        assert_array_equals(Object.keys(list),["0","1"]);
        assert_array_equals([...list.keys()],[0,1]);
        const it=list.entries();
        assert_array_equals(it.next().value,[0,"a"]);
        el.setAttribute("class","a c d");
        assert_array_equals(it.next().value,[1,"c"]);
        assert_array_equals(it.next().value,[2,"d"]);
        const seen=[];
        list.forEach((word,i,self)=>{assert_equals(self,list);seen.push(i+word);});
        assert_array_equals(seen,["0a","1c","2d"]);
        el.removeAttribute("class");
        assert_equals(list[0],undefined);
        assert_false(0 in list);
        assert_array_equals(Object.keys(list),[]);
    },"Token list iteration follows attribute updates");
    test(()=>{
        const list=document.body.classList;
        list.value="one two";
        const d=Object.getOwnPropertyDescriptor(list,"0");
        assert_true(d.enumerable && d.configurable && !d.writable);
        assert_equals(d.value,"one");
        assert_false(Reflect.defineProperty(list,"1",{value:"changed"}));
        assert_false(Reflect.set(list,"9","changed"));
        assert_false(Reflect.deleteProperty(list,"0"));
        assert_true(Reflect.deleteProperty(list,"9"));
        assert_false(Reflect.preventExtensions(list));
        list["01"]=42;
        assert_equals(list["01"],42);
        list.foo="expando";
        assert_equals(list.foo,"expando");
        assert_array_equals(Object.keys(list),["0","1","01","foo"]);
        assert_equals(document.body.className,"one two");
        assert_throws_js(TypeError,()=>DOMTokenList.prototype.item.call({},0));
        assert_throws_js(TypeError,()=>list.supports("x"));
    },"Read-only indices coexist with ordinary properties");
    test(()=>{
        const el=document.createElement("div"), list=el.classList;
        const high="\ud800",low="\udc00";
        list.add(high,low,high,"x\u0000y","\u00a0");
        assert_array_equals([...list],[high,low,"x\u0000y","\u00a0"]);
        assert_equals(el.className,high+" "+low+" x\u0000y \u00a0");
        const root=document.createElement("div");
        root.appendChild(el);
        assert_equals(root.getElementsByClassName(low)[0],el);
        assert_equals(root.getElementsByClassName("\ufffd").length,0);
        list.replace(high,low);
        assert_equals(list.item(0),low);
        list.add({toString(){el.className="changed";return "added"}});
        assert_equals(list.value,"changed added");
    },"DOM strings preserve code units and conversions happen before mutations");
    test(()=>{
        const root=document.createElement("main");
        root.className="a b";
        const items=root.getElementsByClassName(" b\ta a ");
        const one=document.createElement("div"),two=document.createElement("div");
        one.id="first";one.className="a b";two.className="b";
        root.append(one,two);
        assert_array_equals([...items],[one]);
        assert_equals(items.namedItem("first"),one);
        two.classList.add("a");
        one.before(two);
        assert_array_equals([...items],[two,one]);
        one.classList.remove("a");
        assert_array_equals([...items],[two]);
        two.remove();
        assert_equals(items.length,0);
    },"A live class query matches every token in tree order and excludes the root");
    test(()=>{
        for(const prefix of ["","<!doctype html>"]){
            const doc=new DOMParser().parseFromString(prefix+"<p class='Mark É'>ok</p>","text/html");
            assert_equals(doc.compatMode,prefix?"CSS1Compat":"BackCompat");
            assert_equals(doc.getElementsByClassName("MARK É").length,prefix?0:1);
            assert_equals(doc.getElementsByClassName("Mark é").length,0);
            assert_false(doc.querySelector("p").classList.contains("mark"));
        }
    },"Class queries in quirks mode fold only ASCII and leave classList intact");
    "#.to_owned()]);
    assert_eq!(
        result,
        serde_json::json!({"status":0,"count":5,"failures":[]})
    );
}

#[test]
fn class_document_mode_survives_parser_pauses() {
    for (prefix, expected) in [
        ("", "BackCompat 1 2 false"),
        ("<!doctype html>", "CSS1Compat 0 1 false"),
        (
            "<!doctype html PUBLIC \"-//W3C//DTD HTML 3.2 Final//EN\">",
            "BackCompat 1 2 false",
        ),
    ] {
        let (title, _) = super::modules::serve_raw("/index.html", move |_, _, _, _| {
            let html = format!(
                r#"{prefix}<title>pending</title><div class=Left></div>
                <script>const live=document.getElementsByClassName("left");
                    const initial=live.length;
                </script><p class=left>ok</p><script>
                document.title=[document.compatMode,initial,live.length,
                    document.querySelector("div").classList.contains("left")].join(" ");
                </script>"#
            );
            ("200 OK".into(), "text/html".into(), html.into_bytes())
        });
        assert_eq!(title, expected, "{prefix}");
    }
}
