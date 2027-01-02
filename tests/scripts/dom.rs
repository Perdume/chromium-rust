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

#[test]
fn collection_wpt() {
    run_wpt(
        "dom-collections",
        &[
            ("HTMLCollection-delete.html", 4),
            ("HTMLCollection-empty-name.html", 7),
            ("HTMLCollection-iterator.html", 6),
            ("HTMLCollection-live-item-removal.html", 2),
            ("HTMLCollection-live-mutations.window.js", 5),
            ("HTMLCollection-own-props.html", 8),
            ("HTMLCollection-supported-property-indices.html", 7),
            ("HTMLCollection-supported-property-names.html", 6),
        ],
        &[],
        45,
    );
    run_wpt(
        "dom-live-lists",
        &[
            ("NodeList-Iterable.html", 8),
            ("NodeList-live-mutations.window.js", 4),
            ("live-collections-batched-mutations.window.js", 2),
        ],
        &[],
        14,
    );
    run_wpt(
        "dom-tags",
        &[
            ("Document-getElementsByTagName.html", 18),
            ("Document-getElementsByTagNameNS.html", 14),
            ("Element-getElementsByTagName.html", 19),
            ("Element-getElementsByTagNameNS.html", 16),
        ],
        &[
            "Document-Element-getElementsByTagName.js",
            "Document-Element-getElementsByTagNameNS.js",
        ],
        67,
    );
}

#[test]
fn collection_prototype_chromium_baseline() {
    // One of the two assertions differs from WPT in the pinned Chromium.
    // Require the complete original failure message and a successful harness.
    use super::events::{HARNESS, REPORT, check_result_baseline};
    let (title, _) = super::modules::serve_raw(
        "/HTMLCollection-as-prototype.html",
        |path, _, _, _| {
            let (mime, data) = match path {
                "/resources/testharness.js" => ("text/javascript", HARNESS),
                "/resources/testharnessreport.js" => ("text/javascript", REPORT),
                "/HTMLCollection-as-prototype.html" => (
                    "text/html",
                    include_str!(
                        "../../script/tests/upstream/dom-collection-baseline/HTMLCollection-as-prototype.html"
                    ),
                ),
                _ => panic!("unexpected request {path}"),
            };
            ("200 OK".into(), mime.into(), data.as_bytes().to_vec())
        },
    );
    check_result_baseline(
        &serde_json::from_str(&title).unwrap(),
        2,
        include_str!(
            "../../script/tests/upstream/dom-collection-baseline/HTMLCollection-as-prototype-expected.txt"
        ),
    );
}

#[test]
fn collection_name_precedence_and_namespaces() {
    let result = super::file_api::run(vec![r#"
    test(()=>{
        const root=document.createElement("div");
        root.innerHTML='<span name="slot"></span><span id="slot"></span><span id="slot"></span><span id="item"></span>';
        const list=root.children;
        assert_equals(list.slot,list[1]);
        assert_equals(list.namedItem("slot"),list[1]);
        assert_equals(list.item,HTMLCollection.prototype.item);
        assert_equals(list.namedItem("item"),list[3]);
        assert_array_equals(Object.keys(list),["0","1","2","3"]);
        list[1].remove();
        assert_equals(list.slot,list[1]);
        list[1].id="new";
        assert_equals(list.slot,list[0]);
        list[0].removeAttribute("name");
        assert_false("slot" in list);
        assert_equals(list.new,list[1]);
        assert_equals(list.namedItem({toString(){list[1].remove();return "new"}}),null);
    },"All IDs precede names, with a live first match in each group");
    test(()=>{
        const list=document.createElement("p").childNodes;
        assert_throws_js(TypeError,()=>HTMLCollection.prototype.item.call(list,0));
        assert_throws_js(TypeError,()=>NodeList.prototype.item.call(document.body.children,0));
        assert_throws_js(TypeError,()=>HTMLCollection.prototype.namedItem.call({},"foo"));
        assert_false(Reflect.preventExtensions(list));
        const parent=document.createElement("div");
        parent.innerHTML="<i></i><b></b>";
        const fixed=parent.querySelectorAll("*"), second=parent.lastElementChild;
        Object.defineProperty(fixed,"length",{get(){return 1}});
        assert_equals(fixed.item(1),second);
        assert_array_equals([...fixed],[parent.firstElementChild]);
        parent.textContent="";
        assert_equals(fixed[1],second);
        assert_equals(parent.children.length,0);
    },"List methods check their receivers and use the actual collection for item()");
    test(()=>{
        const d=new DOMParser().parseFromString('<r xmlns:a="urn:s"><a:Entry id="one" name="two"/><Entry/></r>',"application/xml");
        const items=d.getElementsByTagNameNS("urn:s","Entry");
        assert_equals(items.length,1);
        assert_equals(items[0].prefix,"a");
        assert_equals(items[0].localName,"Entry");
        assert_equals(d.getElementsByTagName("a:Entry")[0],items.one);
        assert_equals(d.getElementsByTagName("a:entry").length,0);
        assert_equals(d.getElementsByTagNameNS(null,"Entry").length,1);
        assert_equals(items.namedItem("two"),null);
        const copy=items[0].cloneNode(true);
        d.documentElement.appendChild(copy);
        assert_equals(items[1],copy);
    },"XML namespace aliases and qualified names survive clone and insertion");
    test(()=>{
        const el=document.createElement("span");
        el.id="id한";el.className="café";
        document.body.append(el);
        assert_equals(document.getElementById("id"),null);
        assert_equals(document.getElementById("id한"),el);
        assert_equals(document.querySelector(".café"),el);
        assert_equals(document.querySelector(".cafÃ©"),null);
    },"DOM lookup compares complete strings across encodings");
    "#.to_owned()]);
    assert_eq!(
        result,
        serde_json::json!({"status":0,"count":4,"failures":[]})
    );
}

#[test]
fn collection_svg_parser_and_fragment() {
    let (title, _) = super::modules::serve_raw("/index.html", |_, _, _, _| {
        let html = r#"<!doctype html><title>pending</title><body>
          <svg id="icon"><linearGradient id="first" name="ignored"></linearGradient></svg>
          <script>
          const svg=document.getElementById("icon"), ns="http://www.w3.org/2000/svg";
          const list=document.getElementsByTagNameNS(ns,"linearGradient");
          const log=[list.length,svg.namespaceURI===ns,list.first===svg.firstElementChild,
            list.ignored===undefined,document.getElementsByTagName("lineargradient").length];
          svg.innerHTML='<linearGradient id="second"></linearGradient>';
          log.push(list.length,list.first===undefined,list.second===svg.firstElementChild);
          </script>
          <svg><linearGradient id="third"/></svg><script>
          document.title=[...log,list.length,list.third===list[1]].join(" ");
          </script>"#;
        (
            "200 OK".into(),
            "text/html".into(),
            html.as_bytes().to_vec(),
        )
    });
    assert_eq!(title, "1 true true true 0 1 true true 2 true");
}

#[test]
fn attributes_wpt() {
    super::events::run_wpt(
        "dom-attributes",
        &[
            ("Attr-prefix.html", 6),
            ("Document-createAttribute.html", 36),
            ("Element-hasAttribute.html", 2),
            ("Element-hasAttributes.html", 2),
            ("Element-removeAttribute.html", 2),
            ("Element-removeAttributeNS.html", 1),
            ("Element-setAttribute.html", 2),
            ("attributes-namednodemap-cross-document.window.js", 2),
            ("attributes-namednodemap.html", 8),
            ("attributes.html", 67),
            ("namednodemap-supported-property-names.html", 3),
        ],
        &["attributes.js", "productions.js"],
        131,
    );
}

#[test]
fn attributes_identity_observers_and_style() {
    let result = super::file_api::run(vec![
        r#"
    test(()=>{
        const e=document.createElement("div"), map=e.attributes;
        assert_true(map instanceof NamedNodeMap);
        assert_equals(map,e.attributes);
        e.setAttribute("x","initial");
        const a=map.x;
        assert_true(a instanceof Node);
        assert_equals(map.item(0),a);
        const it=map[Symbol.iterator]();
        assert_equals(it.next().value,a);
        e.setAttribute("extra","next");
        assert_equals(it.next().value,map.extra);
        e.removeAttribute("extra");
        assert_true(it.next().done);
        assert_array_equals([...map],[a]);
        assert_equals(map.item(-1),null);
        assert_equals(map[1],undefined);
        assert_false(Reflect.set(map,0,null));
        assert_false(Reflect.deleteProperty(map,"x"));
        assert_throws_js(TypeError,()=>map.getNamedItem.call({}, "x"));
        assert_throws_dom("NotFoundError",()=>map.removeNamedItemNS("ns","x"));
        assert_throws_dom("HierarchyRequestError",()=>e.append(a));
        const clone=e.cloneNode(true);
        assert_not_equals(clone.attributes[0],a);
        assert_equals(clone.attributes[0].ownerElement,clone);
        const replacement=a.cloneNode();
        assert_equals(replacement.ownerElement,null);
        replacement.value="later";
        assert_equals(map.setNamedItem(replacement),a);
        a.value="detached";
        assert_equals(map.x.value,"later");
        assert_equals(clone.attributes.x.value,"initial");
        assert_throws_dom("NotFoundError",()=>e.removeAttributeNode(a));
        assert_equals(map.removeNamedItem("x"),replacement);
        assert_equals(map.length,0);
    },"Attr identity, cloning, receiver checks and detached node state");
    test(()=>{
        const e=document.createElement("div"), m=e.attributes;
        const mo=new MutationObserver(()=>{});
        mo.observe(e,{attributes:true,attributeOldValue:true});
        e.setAttributeNS("urn:s","p:key","one");
        const a=m[0];
        a.nodeValue="two";
        const b=document.createAttributeNS("urn:s","q:key");
        b.textContent="three";
        assert_equals(m.setNamedItemNS(b),a);
        assert_equals(m.removeNamedItemNS("urn:s","key"),b);
        assert_equals(a.value,"two");
        assert_equals(b.ownerElement,null);
        const records=mo.takeRecords();
        assert_array_equals(records.map(r=>r.oldValue),[null,"one","two","three"]);
        for(const r of records){
            assert_equals(r.attributeName,"key");
            assert_equals(r.attributeNamespace,"urn:s");
        }
    },"Namespace and old value are reported once per mutation");
    test(()=>{
        const e=document.createElement("p"),style=e.style;
        e.style="background-color: blue; color: green";
        assert_equals(style,e.style);
        assert_equals(style.backgroundColor,"blue");
        e.setAttributeNS("urn:test","style","color: red");
        assert_equals(style.color,"green");
        e.removeAttributeNS(null,"style");
        assert_equals(e.getAttributeNS("urn:test","style"),"color: red");
        assert_equals(document.contentType,"text/html");
        const xml=new DOMParser().parseFromString("<t/>","image/svg+xml");
        assert_equals(xml.contentType,"image/svg+xml");
    },"Namespace-specific mutation preserves ordinary style declarations");
    "#
        .to_owned(),
    ]);
    assert_eq!(
        result,
        serde_json::json!({"status":0,"count":3,"failures":[]})
    );
}

#[test]
fn attributes_namespace_regressions() {
    use super::events::{HARNESS, REPORT};
    let (title, _) = super::modules::serve_raw(
        "/namespaced-attribute-mutations.html",
        |path, _, _, _| {
            let (mime, data) = match path {
                "/resources/testharness.js" => ("text/javascript", HARNESS),
                "/resources/testharnessreport.js" => ("text/javascript", REPORT),
                "/namespaced-attribute-mutations.html" => (
                    "text/html",
                    include_str!(
                        "../../script/tests/upstream/dom-attributes-partial/namespaced-attribute-mutations.html"
                    ),
                ),
                _ => panic!("unexpected request {path}"),
            };
            ("200 OK".into(), mime.into(), data.as_bytes().to_vec())
        },
    );
    let result: serde_json::Value = serde_json::from_str(&title).unwrap();
    assert_eq!(result["status"], 0);
    assert_eq!(result["count"], 24);
    // A namespaced slot is now ignored during distribution. Keep the
    // remaining iframe navigation failure visible.
    let mut remaining = vec!["A namespaced src attribute does not navigate an iframe"];
    for failure in result["failures"].as_array().unwrap() {
        let name = failure[0].as_str().unwrap();
        let Some(i) = remaining.iter().position(|n| *n == name) else {
            panic!("unexpected WPT failure {failure}")
        };
        remaining.remove(i);
        eprintln!("unimplemented: {failure}");
    }
    assert!(
        remaining.is_empty(),
        "remove resolved exceptions: {remaining:?}"
    );
}

#[test]
fn attributes_prefix_chromium_baseline() {
    // All three prefix replacement checks differ from WPT in the pinned Chromium.
    // Require the complete original failure message and a successful harness.
    // This document contains one inline script and no fixture elements.
    // Collect the full JSON in the worker, before the host limits the title.
    use super::events::{check_result_baseline, window_script};
    let html = include_str!(
        "../../script/tests/upstream/dom-attributes-baseline/Element-setAttributeNodeNS.html"
    );
    assert_eq!(html.matches("<script>").count(), 1);
    let (_, body) = html.split_once("<script>").unwrap();
    let title = window_script(body.trim_end().strip_suffix("</script>").unwrap());
    check_result_baseline(
        &serde_json::from_str(&title).unwrap(),
        3,
        include_str!(
            "../../script/tests/upstream/dom-attributes-baseline/Element-setAttributeNodeNS-expected.txt"
        ),
    );
}

#[test]
fn attributes_reach_layout() {
    use std::{fs, io::BufReader, process::Command};
    let page = std::env::temp_dir().join(format!("attr-layout-{}.html", std::process::id()));
    let image = page.with_extension("png");
    fs::write(
        &page,
        r#"<!doctype html>
    <style>body{margin:0}div{height:56px;background:red}div.base{background:#13667b}</style>
    <div class="none"></div><div></div><div class="base" style="background:red"></div>
    <script>
    const [a,b,c]=document.getElementsByTagName('div');
    a.attributes.class.value="base";
    const style=document.createAttribute("style");
    style.textContent="background-color:#ffbd56";
    b.attributes.setNamedItem(style);
    b.setAttributeNS("urn:n","style","background:red");
    c.attributes.removeNamedItem("style");
    </script>"#,
    )
    .unwrap();
    for scale in [1usize, 2] {
        let run = Command::new(super::binary())
            .env("PATH", "")
            .env_remove("DISPLAY")
            .args([
                "--width",
                &(440 * scale).to_string(),
                "--height",
                &(250 * scale).to_string(),
                "--device-scale-factor",
                &scale.to_string(),
                "--file",
            ])
            .arg(&page)
            .arg("--screenshot")
            .arg(&image)
            .output()
            .unwrap();
        assert!(run.status.success(), "{run:?}");
        let mut reader = png::Decoder::new(BufReader::new(fs::File::open(&image).unwrap()))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        for (y, rgb) in [
            (20, [19, 102, 123]),
            (84, [255, 189, 86]),
            (140, [19, 102, 123]),
        ] {
            let pos = info.line_size * y * scale;
            assert_eq!(pixels[pos..pos + 3], rgb, "scale {scale} row {y}");
        }
    }
    fs::remove_file(page).unwrap();
    fs::remove_file(image).unwrap();
}

#[test]
fn select_option_wpt() {
    super::events::run_wpt(
        "dom-select",
        &[
            ("option-element-constructor.html", 11),
            ("option-form.html", 1),
            ("option-index.html", 4),
            ("option-label.html", 12),
            ("option-selected.html", 3),
            ("option-text-backslash.html", 1),
            ("option-text-label.html", 2),
            ("option-text-recurse.html", 11),
            ("option-text-setter.html", 1),
            ("option-text-spaces.html", 50),
            ("option-value.html", 12),
            ("common-HTMLOptionsCollection-add.html", 3),
            ("common-HTMLOptionsCollection-namedItem.html", 6),
            ("common-HTMLOptionsCollection.html", 8),
            ("inserted-or-removed.html", 5),
            ("option-selectedness-script-mutation.html", 5),
            ("select-add-optgroup.html", 1),
            ("select-add.html", 2),
            ("select-ask-for-reset.html", 3),
            ("select-defineProperty.html", 1),
            ("select-multiple.html", 3),
            ("select-named-getter.html", 4),
            ("select-remove.html", 4),
            ("select-selectedOptions-and-selected.html", 1),
            ("select-selectedOptions-and-value.html", 1),
            ("select-selectedOptions-nesting.window.js", 11),
            ("select-selectedOptions.html", 10),
            ("select-value.html", 4),
            ("selected-index.html", 14),
        ],
        &["option-label-value.js"],
        194,
    );
}

#[test]
fn select_reset_and_move() {
    let result = super::file_api::run(vec![
        r#"
    test(()=>{
        const form=document.createElement("form"),s=document.createElement("select");
        const a=new Option("a","a",true,true),b=new Option("b");
        form.append(s);
        s.append(a,b);
        const list=s.options, live=s.selectedOptions;
        assert_true(list instanceof HTMLOptionsCollection);
        assert_true(list instanceof HTMLCollection);
        assert_equals(list,s.options);
        list.selectedIndex=1;
        let calls=0;
        form.addEventListener("reset",e=>{
            ++calls;
            assert_true(e.bubbles);
            assert_true(e.cancelable);
            form.reset();
            e.preventDefault();
        },{once:true});
        form.reset();
        assert_equals(calls,1);
        assert_array_equals([...live],[b]);
        form.reset();
        assert_array_equals([...live],[a]);
        b.defaultSelected=true;
        assert_array_equals([...live],[b]);
        assert_array_equals([...s],[a,b]);
    },"Canceled, nested and successful resets preserve the correct live lists");
    test(()=>{
        const x=document.createElement("select"),y=document.createElement("select");
        const a=new Option("a"),b=new Option("b"), c=new Option("c");
        x.append(a,b);
        y.append(c);
        const xs=x.selectedOptions,ys=y.selectedOptions;
        y.insertBefore(a,c);
        assert_array_equals([...xs],[b]);
        assert_array_equals([...ys],[a]);
        assert_equals(b.index,0);
        assert_equals(c.index,1);
        assert_equals(y[0],a);
        y[0]=null;
        assert_equals(y[0],c);
        assert_array_equals([...ys],[c]);
        assert_throws_js(TypeError,()=>y.options[0]=document.createElement("p"));
        assert_throws_dom("NotFoundError",()=>x.add(c,a));
        assert_equals(y[0],c);
    },"Moving selected options updates both selects and removal selects the next option");
    test(()=>{
        const s=document.createElement("select");
        s.innerHTML="<optgroup disabled><option>disabled</option></optgroup><option>next</option>";
        assert_equals(s.value,"next");
        s.selectedIndex=-1;
        s.options[0].setAttributeNS("urn:test","selected","");
        assert_equals(s.selectedIndex,-1);
        s.options[0].text="\ud800\t  끝";
        assert_equals(s.options[0].value,"\ud800 끝");
        s.options.length=100001;
        assert_equals(s.length,2);
    },"Disabled groups, namespace isolation, code units and the Blink list limit");
    "#
        .to_owned(),
    ]);
    assert_eq!(
        result,
        serde_json::json!({"status":0,"count":3,"failures":[]})
    );
}

#[test]
fn select_checked_layout() {
    let html = r#"<!doctype html><title>pending</title><style>
    body{margin:0}select,option{display:block;appearance:none;padding:0;border:none;margin:0;width:240px}
    option{height:50px;background:#ffbd56}option:checked{background:#13667b}
    </style><select size="2"><option selected>one<option>two</select>
    <script>
    const s=document.querySelector('select');
    function report(){
        document.title=[s.value,document.querySelector('option:checked')===s[1],s[0].defaultSelected,s[0].selected].join(" ");
    }
    report();
    requestAnimationFrame(()=>{s.selectedIndex=1;report()});
    </script>"#;
    assert_form_colors(
        "select-layout",
        html,
        ["one false true true", "two true true false"],
    );
}

#[test]
fn validity_layout() {
    assert_form_colors(
        "validation-layout",
        r#"<!doctype html><title>pending</title>
    <style>body{margin:0}form,fieldset{display:block;padding:0;margin:0;border:none;width:240px;height:50px}
    form:invalid,fieldset:invalid{background:#13667b}
    form:valid,fieldset:valid{background:#ffbd56}
    fieldset{position:absolute;top:50px}
    select{display:none}</style>
    <form><select required><option value="">Choose<option>OK</select></form>
    <fieldset><select required><option>OK</select></fieldset>
    <script>
    const [a,b]=document.querySelectorAll("select");
    const report=()=>document.title=[a.matches(":invalid"),b.matches(":invalid")].join(" ");
    report();
    requestAnimationFrame(()=>{a.selectedIndex=1;b.setCustomValidity("bad");report()});
    </script>"#,
        ["true false", "false true"],
    );
}

fn assert_form_colors(name: &str, html: &str, titles: [&str; 2]) {
    use std::{fs, io::BufReader, process::Command};
    let page = std::env::temp_dir().join(format!("{name}-{}.html", std::process::id()));
    let image = page.with_extension("png");
    fs::write(&page, html).unwrap();
    let on = [19, 102, 123];
    let off = [255, 189, 86];
    for (budget, title, colors) in [("0", titles[0], [on, off]), ("17", titles[1], [off, on])] {
        let out = Command::new(super::binary())
            .env("PATH", "")
            .env_remove("DISPLAY")
            .args([
                "--width=360",
                "--height=240",
                "--virtual-time-budget",
                budget,
                "--file",
            ])
            .arg(&page)
            .arg("--screenshot")
            .arg(&image)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).lines().next(),
            Some(title)
        );
        let mut reader = png::Decoder::new(BufReader::new(fs::File::open(&image).unwrap()))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        for (y, rgb) in [20, 70].into_iter().zip(colors) {
            let pos = info.line_size * y;
            assert_eq!(pixels[pos..pos + 3], rgb, "budget {budget} row {y}");
        }
    }
    fs::remove_file(page).unwrap();
    fs::remove_file(image).unwrap();
}

#[test]
fn validity_events_and_ownership() {
    let result = super::file_api::run(vec![
        r#"
    test(()=>{
        const s=document.createElement("select"), state=s.validity;
        assert_true(state instanceof ValidityState);
        assert_equals(state,s.validity);
        assert_throws_js(TypeError,()=>new ValidityState());
        assert_throws_js(TypeError,()=>s.checkValidity.call(document.createElement("input")));
        s.setCustomValidity("오류\r\n\ud800\r끝");
        assert_equals(s.validationMessage,"오류\n\ud800\n끝");
        assert_true(state.customError);
        s.disabled=true;
        assert_false(state.valid);
        assert_true(s.checkValidity());
        assert_equals(s.validationMessage,"");
        assert_false(s.matches(":invalid"));
        s.setCustomValidity("");
        s.required=true;
        assert_true(state.valueMissing);
        s.disabled=false;
        s.append(document.createElement("hr"),new Option("","",true,true));
        assert_true(state.valid);
        s.firstChild.remove();
        assert_false(state.valid);
    },"Live state, scoped receivers, message normalization and a leading hr");
    test(()=>{
        const form=document.createElement("form"), log=[];
        document.body.append(form);
        form.id="signup";
        const a=document.createElement("input"), b=document.createElement("textarea"),
        c=document.createElement("select"), d=document.createElement("input");
        for(const v of [a,b,c,d])v.required=true;
        form.append(a,b);
        c.setAttribute("form",form.id);
        document.body.append(c);
        const list=form.elements;
        assert_array_equals([...list],[a,b,c]);
        form.addEventListener("invalid",()=>log.push("bubble"));
        form.addEventListener("invalid",()=>log.push("capture"),true);
        a.addEventListener("invalid",e=>{
            log.push("a");
            assert_false(e.bubbles);
            assert_true(e.cancelable);
            e.preventDefault();
            b.remove(); a.remove(); form.append(d);
        });
        b.addEventListener("invalid",()=>log.push("b"));
        c.addEventListener("invalid",()=>log.push("c"));
        d.addEventListener("invalid",()=>log.push("d"));
        assert_false(form.checkValidity());
        assert_array_equals(log,["capture","a","c"]);
        assert_array_equals([...list],[d,c]);
        c.required=false;
        d.addEventListener("invalid",()=>d.remove());
        assert_true(form.reportValidity());
        assert_array_equals(log,["capture","a","c","capture","d"]);
        form.remove();c.remove();
    },"Invalid handlers mutate the form without changing the iteration snapshot");
    test(()=>{
        const f=document.createElement("form"), a=document.createElement("input"),
        t=document.createElement("textarea"), b=document.createElement("button");
        f.append(a,t,b);document.body.append(f);
        a.type="checkbox";a.required=true;t.defaultValue="a";t.value="b";
        let submits=0,invalids=0;
        f.addEventListener("submit",e=>{
            submits++;
            assert_true(e.bubbles && e.cancelable);
            assert_equals(e.submitter,b);
            e.preventDefault();
            f.requestSubmit(b);
        });
        a.oninvalid=e=>{invalids++;e.preventDefault()};
        f.requestSubmit(b);
        assert_equals(invalids,1);
        assert_equals(submits,0);
        b.formNoValidate=true;
        f.requestSubmit(b);
        assert_equals(submits,1);
        assert_throws_js(TypeError,()=>f.requestSubmit(t));
        assert_throws_dom("NotFoundError",()=>f.requestSubmit(document.createElement("button")));
        a.checked=true;t.setCustomValidity("keep");f.reset();
        assert_false(a.checked);
        assert_equals(t.value,"a");
        assert_equals(t.validationMessage,"keep");
        t.focus();assert_equals(document.activeElement,t);
        t.blur();assert_equals(document.activeElement,document.body);
        f.remove();
    },"Submitter validation, nested requestSubmit and value reset");
    "#
        .to_owned(),
    ]);
    assert_eq!(
        result,
        serde_json::json!({"status":0,"count":3,"failures":[]})
    );
}

#[test]
fn validity_wpt() {
    super::events::run_wpt(
        "dom-validity",
        &[
            ("form-validation-checkValidity.html", 130),
            ("form-validation-reportValidity.html", 130),
            ("form-validation-validity-badInput.html", 11),
            ("form-validation-validity-customError.html", 8),
            ("form-validation-validity-patternMismatch.html", 85),
            ("form-validation-validity-rangeOverflow-weekmonth.html", 19),
            ("form-validation-validity-rangeOverflow.html", 49),
            ("form-validation-validity-rangeUnderflow-weekmonth.html", 19),
            ("form-validation-validity-rangeUnderflow.html", 47),
            ("form-validation-validity-stepMismatch.html", 28),
            ("form-validation-validity-tooLong.html", 63),
            ("form-validation-validity-tooShort.html", 63),
            ("form-validation-validity-typeMismatch.html", 11),
            ("form-validation-validity-valid-weekmonth.html", 8),
            ("form-validation-validity-valid.html", 35),
            ("form-validation-validity-valueMissing-weekmonth.html", 19),
            ("form-validation-validity-valueMissing.html", 78),
            ("form-validation-willValidate-datalist.html", 17),
            ("form-validation-willValidate.html", 73),
            ("button-checkvalidity.html", 1),
            ("button-setcustomvalidity.html", 1),
            ("button-validationmessage.html", 1),
            ("button-validity.html", 1),
            ("button-willvalidate-readonly-attribute.html", 1),
            ("button-willvalidate.html", 1),
            ("disabled-001.html", 5),
            ("disabled-nested-legend.html", 4),
            ("fieldset-checkvalidity.html", 1),
            ("fieldset-setcustomvalidity.html", 1),
            ("fieldset-validationmessage.html", 1),
            ("fieldset-validity.html", 1),
            ("fieldset-willvalidate.html", 1),
            ("form-checkvalidity.html", 1),
            ("input-checkvalidity.html", 1),
            ("input-setcustomvalidity.html", 1),
            ("input-validationmessage.html", 1),
            ("input-validity.html", 1),
            ("input-willvalidate.html", 1),
            ("required_attribute.html", 1),
            ("output-setcustomvalidity.html", 1),
            ("output-validity.html", 1),
            ("select-setcustomvalidity.html", 1),
            ("select-validity.html", 6),
            ("select-validity.tentative.html", 2),
            ("select-willvalidate-readonly-attribute.html", 1),
            ("textarea-setcustomvalidity.html", 1),
        ],
        &["support/validator.js"],
        933,
    );
}

#[test]
fn submission_entry_snapshots() {
    let result=super::file_api::run(vec![r#"
    test(()=>{
        const f=document.createElement("form");
        f.innerHTML='<input name="k" value="one"><input name="k" value="two"><input type=file name="empty">';
        let calls=0, seen;
        f.onformdata=e=>{
            ++calls;
            assert_true(e instanceof FormDataEvent);
            assert_true(e.isTrusted && e.bubbles && !e.cancelable);
            const data=seen=e.formData;
            assert_array_equals(data.getAll("k"),["one","two"]);
            assert_throws_dom("InvalidStateError",()=>new FormData(f));
            f.elements[0].value="later";
            data.delete("k");
            data.append("k","a\rb\nc");
        };
        const copy=new FormData(f);
        assert_equals(calls,1);
        assert_not_equals(copy,seen);
        assert_equals(copy.get("empty"),seen.get("empty"));
        assert_equals(copy.get("k"),"a\rb\nc");
        seen.set("k","after");
        assert_equals(copy.get("k"),"a\rb\nc");
        f.onformdata=null;
        assert_equals(new FormData(f).get("k"),"later");
        assert_throws_js(TypeError,()=>new FormData(null));
        assert_throws_js(TypeError,()=>new FormData(undefined,{}));
        assert_throws_js(TypeError,()=>new SubmitEvent("submit",{submitter:document.createElementNS("http://www.w3.org/2000/svg","svg")}));
    },"Separate lists retain File identity and reject recursive construction");
    test(()=>{
        const f=document.createElement("form");
        document.body.append(f);
        f.innerHTML='<input required name=title><button name=action value=save>Go</button><input type=reset>';
        const [a,b,r]=f.elements;
        const log=[];
        a.oninvalid=()=>log.push("invalid");
        f.onsubmit=e=>{
            assert_true(e instanceof SubmitEvent);
            assert_true(e.cancelable && e.bubbles && e.isTrusted);
            assert_equals(e.submitter,b);
            log.push("submit");
            f.requestSubmit();
            a.value="changed";
        };
        f.onformdata=e=>{
            log.push([...e.formData.values()].join("/"));
            f.submit();
        };
        b.click();
        assert_array_equals(log,["invalid"]);
        f.submit();
        a.value="filled";b.click();
        assert_array_equals(log,["invalid","","submit","changed/save"]);
        r.click();
        assert_equals(a.value,"");
        b.formNoValidate=true;
        f.addEventListener("submit",e=>e.preventDefault(),{once:true});
        b.click();
        assert_array_equals(log,["invalid","","submit","changed/save","submit"]);
        f.remove();
        b.click();
        assert_equals(log.length,5);
    },"Validation, submission, cancellation and reset share the native click path");
    test(()=>{
        const f=document.createElement("form");
        f.innerHTML='<fieldset disabled><legend><input name=k value=first></legend><input name=k value=skip></fieldset>'+
          '<datalist><input name=k value=skip></datalist><input type=hidden name=_ChArSeT_ value=bad>'+
          '<textarea name=msg dir=auto dirname=lang>123 שלום</textarea>'+
          '<select name=k multiple><optgroup disabled><option selected>skip</optgroup><option selected>last</select>';
        const d=new FormData(f);
        assert_array_equals(d.getAll("k"),["first","last"]);
        assert_array_equals([...d.keys()],["k","_ChArSeT_","msg","lang","k"]);
        assert_equals(d.get("lang"),"rtl");
        assert_equals(d.get("_ChArSeT_"),"UTF-8");
    },"Skipped descendants, direction and charset entries respect order");
    test(()=>{
        const f=document.createElement("form");
        f.innerHTML='<input type=checkbox name=x checked><input type=radio name=r checked value=a><input type=radio name=r value=b>';
        document.body.append(f);
        const [x,a,b]=f.elements;
        x.indeterminate=true;
        x.onclick=e=>{
            assert_false(new FormData(f).has("x"));
            assert_false(x.indeterminate);
            e.preventDefault();
        };
        x.click();
        assert_true(x.checked && x.indeterminate);
        assert_equals(new FormData(f).get("x"),"on");
        b.addEventListener("click",e=>{assert_equals(new FormData(f).get("r"),"b");e.preventDefault()},{once:true});
        b.click();
        assert_true(a.checked && !b.checked);
        b.click();
        assert_equals(new FormData(f).get("r"),"b");
        assert_true(b.cloneNode().checked);
        f.reset();
        assert_equals(new FormData(f).get("r"),"a");
        f.remove();
    },"Checked state during canceled activation is visible to FormData");
    "#.to_owned()]);
    assert_eq!(
        result,
        serde_json::json!({"status":0,"count":4,"failures":[]})
    );
}

#[test]
fn submission_wpt() {
    super::events::run_wpt(
        "dom-form-data",
        &[
            ("FormDataEvent.window.js", 2),
            ("append-formelement.html", 8),
            ("checkbox-click-events.html", 4),
            ("checkbox.html", 6),
            ("constructor-formelement.html", 1),
            ("constructor-submitter.html", 9),
            ("delete-formelement.html", 4),
            ("form-submitters.html", 5),
            ("get-formelement.html", 6),
            ("has-formelement.html", 3),
            ("input-type-checkbox.html", 7),
            ("radio-click-events.html", 4),
            ("radio-disconnected-group-owner.html", 8),
            ("radio-groupname-case.html", 7),
            ("radio-input-cancel.html", 2),
            ("radio-morphed.html", 1),
            ("radio-multiple-selected.html", 1),
            ("radio.html", 12),
            ("set-formelement.html", 8),
        ],
        &[],
        98,
    );
}

#[test]
fn submission_shadow_regressions() {
    let result = super::file_api::run(vec![
        include_str!("../../script/tests/upstream/SubmitEvent.window.js").to_owned(),
    ]);
    assert_eq!(
        result,
        serde_json::json!({"status":0,"count":7,"failures":[]})
    );
}

#[test]
fn shadow_wpt() {
    super::events::run_wpt(
        "dom-shadow",
        &[
            ("Document-prototype-adoptNode.html", 2),
            ("Document-prototype-importNode.html", 2),
            ("Element-interface-attachShadow.html", 6),
            ("Element-interface-shadowRoot-attribute.html", 3),
            ("Extensions-to-Event-Interface.html", 16),
            ("HTMLSlotElement-interface.html", 18),
            ("Node-prototype-cloneNode.html", 4),
            ("ShadowRoot-interface.html", 12),
            ("Slottable-mixin.html", 4),
            (
                "assign-slottables-after-removing-shadow-tree-from-document.html",
                1,
            ),
            ("attach-shadow-non-html-namespace.html", 304),
            ("event-inside-slotted-node.html", 20),
            ("form-control-form-attribute.html", 3),
            ("getElementById-dynamic-001.html", 1),
            ("getElementById-dynamic-002.html", 1),
            ("imperative-slot-api-cross-shadow-root.html", 2),
            ("imperative-slot-api-disconnected.html", 1),
            ("imperative-slot-api-slotchange.html", 13),
            ("imperative-slot-api.html", 16),
            ("input-type-radio.html", 1),
            ("inserting-fragment-under-shadow-host.html", 1),
            ("shadow-root-clonable.html", 6),
            ("slotchange-event.html", 32),
            ("slotchange.html", 17),
            ("slots-fallback-in-document.html", 2),
            ("slots-fallback.html", 13),
            ("slots-outside-shadow-dom.html", 1),
            ("slots.html", 26),
        ],
        &[
            "common.js",
            "resources/event-path-test-helpers.js",
            "resources/shadow-dom.js",
        ],
        528,
    );
}

#[test]
fn shadow_boundaries() {
    let result=super::file_api::run(vec![r#"
    test(()=>{
        const h=document.createElement('div'), root=h.attachShadow({mode:'open'});
        const child=root.appendChild(document.createElement('section'));
        const hidden=child.attachShadow({mode:'closed',clonable:true});
        hidden.innerHTML='<input id="k">';
        const input=hidden.firstChild;
        assert_equals(child.shadowRoot,null);
        assert_equals(hidden.parentNode,null);
        assert_false(h.contains(child));
        assert_false(input.isConnected);
        assert_equals(input.getRootNode(),hidden);
        assert_equals(input.getRootNode({composed:true}),h);
        assert_throws_dom("HierarchyRequestError",()=>hidden.append(h));
        assert_throws_dom("HierarchyRequestError",()=>hidden.append(root));
        document.body.append(h);
        assert_true(input.isConnected);
        assert_equals(input.getRootNode({composed:true}),document);
        assert_equals(document.getElementById('k'),null);
        input.focus();
        assert_equals(document.activeElement,h);
        assert_equals(root.activeElement,child);
        assert_equals(hidden.activeElement,input);
        h.remove();
        document.body.append(h);
        assert_equals(root.activeElement,null);
        assert_equals(hidden.activeElement,null);
        assert_equals(document.activeElement,document.body);
        const other=document.implementation.createHTMLDocument();
        other.adoptNode(h);
        assert_false(input.isConnected);
        assert_equals(input.ownerDocument,other);
        assert_equals(hidden.ownerDocument,other);
        assert_equals(input.getAttributeNode("id").ownerDocument,other);
    },"Host ancestry, focus and adoption span nested roots while selectors do not");
    test(()=>{
        const h=document.createElement("div");
        const r=h.attachShadow({mode:"closed"});
        const button=r.appendChild(document.createElement("button"));
        const seen=[];
        h.addEventListener("x",e=>{
            seen.push(e.eventPhase,e.target===h,e.composedPath().length);
            button.remove();
        },true);
        r.addEventListener("x",e=>seen.push(e.eventPhase,e.target===button,e.composedPath().length),true);
        h.addEventListener("x",e=>seen.push(e.eventPhase,e.target===h,e.composedPath().length));
        const evt=new Event("x",{composed:true});
        button.dispatchEvent(evt);
        assert_array_equals(seen,[2,true,1,1,true,3,2,true,1]);
        assert_equals(evt.target,h);
        assert_array_equals(evt.composedPath(),[]);
        r.append(button);
        const local=new Event("x",{bubbles:true});
        button.dispatchEvent(local);
        assert_equals(local.target,null);
    },"Capture freezes closed paths before a callback moves the target");
    test(()=>{
        const h=document.createElement("span");
        h.innerHTML='<template shadowrootmode=open><span>inert</span></template>';
        assert_equals(h.shadowRoot,null);
        h.setHTMLUnsafe('<template shadowrootmode=open shadowrootclonable><b>first</b></template>');
        const root=h.shadowRoot;
        assert_equals(root.innerHTML,"<b>first</b>");
        assert_throws_dom("NotSupportedError",()=>h.attachShadow({mode:"closed"}));
        const copy=document.importNode(h,false);
        assert_equals(copy.shadowRoot.innerHTML,root.innerHTML);
        assert_not_equals(copy.shadowRoot,root);
        assert_equals(h.attachShadow({mode:"open"}),root);
        assert_equals(root.innerHTML,"");
        assert_throws_dom("NotSupportedError",()=>h.attachShadow({mode:"open"}));
    },"Only an existing declarative root of matching mode can be reattached");
    test(()=>{
        const h=document.createElement("div");
        const root=h.attachShadow({mode:"open"});
        const list=root.styleSheets;
        root.innerHTML='<style>p{color:red}</style><style type="text/plain">no</style>';
        assert_true(list instanceof StyleSheetList);
        assert_equals(list.length,0);
        document.body.append(h);
        assert_equals(list.length,1);
        assert_equals(list[0].ownerNode,root.firstChild);
        assert_true(list[0] instanceof CSSStyleSheet);
        assert_equals(list.item(0),root.firstChild.sheet);
        assert_equals(list.item(1),null);
        assert_equals(document.styleSheets.length,0);
        h.remove();
        assert_equals(list.length,0);
    },"Inline stylesheet lists are live and confined to the owning tree");
    "#.to_owned()]);
    assert_eq!(
        result,
        serde_json::json!({"status":0,"count":4,"failures":[]})
    );
}

#[test]
fn adjacent_insertion_wpt() {
    run_wpt(
        "dom-adjacent",
        &[
            ("Element-insertAdjacentElement.html", 6),
            ("Element-insertAdjacentText.html", 6),
            ("insert-adjacent.html", 14),
        ],
        &[],
        26,
    );
    run_wpt(
        "parsing-adjacent",
        &[
            ("insert-adjacent-parent-errors.html", 7),
            ("insert-adjacent.html", 4),
            ("insert_adjacent_html.html", 31),
        ],
        &["insert_adjacent_html.js"],
        42,
    );
}

#[test]
fn geometry_cssom_view_wpt() {
    run_wpt(
        "cssom-geometry",
        &[
            ("DOMRectList.html", 2),
            ("GetBoundingRect.html", 1),
            ("cssom-getBoundingClientRect-001.html", 2),
            ("cssom-getBoundingClientRect-002.html", 1),
            ("cssom-getClientRects-002.html", 1),
            ("cssom-getClientRects.html", 1),
            ("getBoundingClientRect-empty-inline-002.html", 4),
            ("getBoundingClientRect-empty-inline.html", 1),
            ("getBoundingClientRect-newline.html", 1),
            ("offsetParent-body-and-html.html", 6),
            ("offsetParent-fixed.html", 2),
            ("offsetTop-offsetLeft-nested-offsetParents.html", 1),
            ("offsetTopLeft-border-box.html", 28),
            (
                "scrollWidthHeight-child-border-within-padding.tentative.html",
                5,
            ),
            ("scrollWidthHeight-flex-column-padding-001.html", 2),
            (
                "scrollWidthHeight-overflow-visible-negative-margins.html",
                50,
            ),
        ],
        &[],
        108,
    );
}

#[test]
fn cssom_declaration_wpt() {
    run_wpt(
        "cssom-declaration",
        &[
            ("variable-cssText.html", 11),
            ("CSSStyleDeclaration-indexed-properties.html", 6),
            ("CSSStyleDeclaration-iterator.html", 1),
            ("computed-style-set-property.html", 5),
            ("css-style-attribute-modifications.html", 1),
            ("cssom-cssText-serialize.html", 1),
            ("cssom-cssstyledeclaration-set.html", 1),
            ("cssom-getPropertyValue-common-checks.html", 11),
            ("cssom-setProperty-shorthand.html", 76),
            ("cssstyledeclaration-csstext-all-shorthand.html", 6),
            ("cssstyledeclaration-csstext-final-delimiter.html", 3),
            ("cssstyledeclaration-csstext-important.html", 1),
            ("cssstyledeclaration-csstext.html", 11),
            ("cssstyledeclaration-custom-properties.html", 1),
            ("cssstyledeclaration-mutationrecord-001.html", 1),
            ("cssstyledeclaration-mutationrecord-002.html", 1),
            ("cssstyledeclaration-mutationrecord-003.html", 1),
            ("cssstyledeclaration-mutationrecord-004.html", 1),
            ("cssstyledeclaration-mutationrecord-005.html", 1),
            ("cssstyledeclaration-properties.html", 1),
            ("cssstyledeclaration-registered-custom-properties.html", 2),
            ("cssstyledeclaration-removeProperty-all.html", 2),
            ("cssstyledeclaration-setter-attr.html", 2),
            ("cssstyledeclaration-setter-declarations.html", 4),
            ("cssstyledeclaration-setter-form-controls.html", 8),
            ("cssstyledeclaration-setter-logical.html", 1),
            ("getComputedStyle-animations-replaced-into-ib-split.html", 1),
            ("getComputedStyle-basic.html", 4),
            ("getComputedStyle-calc.html", 5),
            ("getComputedStyle-display-none-001.html", 2),
            ("getComputedStyle-display-none-002.html", 1),
            ("getComputedStyle-display-none-003.html", 1),
            ("getComputedStyle-display-none-shadow-invalidation.html", 2),
            ("getComputedStyle-getter-v-properties.tentative.html", 10),
            ("getComputedStyle-important.html", 2),
            ("getComputedStyle-insets-absolute-roundtrip.html", 4),
            (
                "getComputedStyle-layout-dependent-removed-ib-sibling.html",
                1,
            ),
            (
                "getComputedStyle-layout-dependent-replaced-into-ib-split.html",
                1,
            ),
            ("getComputedStyle-line-height.html", 4),
            ("getComputedStyle-live.html", 1),
            ("getComputedStyle-logical-enumeration.html", 1),
            ("getComputedStyle-margins-roundtrip.html", 4),
            ("getComputedStyle-math-function-percentage.html", 12),
            ("getComputedStyle-mutations.html", 9),
            ("getComputedStyle-pointerEvents.html", 3),
            ("getComputedStyle-property-order.html", 1),
            ("getComputedStyle-pseudo-class.html", 1),
            ("getComputedStyle-pseudo-shadow.html", 2),
            ("getComputedStyle-resolved-colors.html", 13),
            ("getComputedStyle-resolved-min-max-clamping.html", 1),
            ("getComputedStyle-resolved-min-size-auto.html", 16),
            ("getComputedStyle-root-variables.html", 1),
            ("getComputedStyle-root.html", 1),
            ("getComputedStyle-shadow-inherit.html", 2),
            ("getComputedStyle-style-element-updates.html", 4),
            ("getComputedStyle-visibility-nominal-case.html", 2),
            ("getComputedStyle-visibility-override.html", 2),
            ("getComputedStyle-visibility-unset.html", 2),
            ("getComputedStyle-width-scroll.tentative.html", 1),
            ("offsetParent_element_test.html", 2),
            ("scrollWidthHeight-negative-margin-001.html", 4),
        ],
        &[],
        283,
    );
}

#[test]
fn sheet_rules_wpt() {
    run_wpt(
        "cssom-rules",
        &[
            ("CSSConditionRule-conditionText.html", 1),
            ("CSSFontFaceRule.html", 1),
            ("CSSGroupingRule-cssRules.html", 1),
            ("CSSGroupingRule-insertRule-computed.html", 1),
            ("CSSGroupingRule-insertRule.html", 7),
            ("CSSRuleList.html", 1),
            ("CSSStyleRule-selectorText-setter.html", 7),
            ("CSSStyleRule.html", 10),
            ("CSSStyleSheet-constructable-cssRules.html", 1),
            (
                "CSSStyleSheet-constructable-disabled-regular-sheet-insertion.html",
                1,
            ),
            ("CSSStyleSheet-constructable-duplicate.html", 4),
            ("CSSStyleSheet-constructable-invalidation.html", 3),
            ("CSSStyleSheet-constructable-replace-cssRules.html", 2),
            ("CSSStyleSheet-constructable-replace-thenable.html", 1),
            ("CSSStyleSheet-insertRule-computed.html", 1),
            ("CSSStyleSheet-replace-detach-old-rules.html", 4),
            ("CSSStyleSheet-replace-parse-errors.html", 8),
            ("CSSStyleSheet.html", 17),
            ("MediaList-parsing.html", 13),
            ("MediaList.html", 1),
            (
                "StyleSheetList-constructable-shadow-with-style-recalc.html",
                1,
            ),
            ("StyleSheetList-constructable-shadow.html", 1),
            ("StyleSheetList-constructable-with-style-recalc.html", 1),
            ("StyleSheetList-constructable.html", 1),
            ("StyleSheetList.html", 1),
            ("adoptedstylesheets-cascade-order.html", 13),
            ("adoptedstylesheets-modify-array-and-sheet.html", 3),
            ("cssstyledeclaration-all-shorthand.html", 27),
            ("cssstyledeclaration-mutability.html", 3),
            ("cssstyledeclaration-nested.html", 1),
            ("insertRule-font-face.html", 1),
            ("insertRule-no-index.html", 2),
            ("insertRule-syntax-error-01.html", 1),
            ("medialist-appendmedium-parse-single-and-dedup.html", 3),
            ("medialist-deletemedium-parse-and-remove-all.html", 2),
            ("medialist-interfaces-001.html", 4),
            ("medialist-interfaces-002.html", 3),
            ("medialist-interfaces-004.html", 2),
            ("mediaquery-sort-dedup.html", 2),
            ("preferred-stylesheet-reversed-order.html", 1),
            ("selectorText-modification-restyle-002.html", 2),
            ("style-cssText-mutations.html", 4),
            ("style-set-cssText.html", 3),
        ],
        &[],
        167,
    );
}

#[test]
fn sheet_serialization_wpt() {
    run_wpt(
        "cssom-serialization",
        &[
            ("CSSStyleRule-set-selectorText-namespace.html", 5),
            ("serialize-media-rule.html", 12),
        ],
        &[],
        17,
    );
}

#[test]
fn animation_keyframes_wpt() {
    run_wpt(
        "cssom-keyframes",
        &[
            ("animation-name-case-sensitive.html", 1),
            ("animation-name-inline-style.html", 1),
            ("keyframes-rule-caching.html", 1),
            ("keyframes-unrelated-custom-property.html", 1),
            ("revert-rule-keyframes-dynamic.html", 2),
            ("revert-rule-keyframes.html", 2),
            ("CSSKeyframeRule-keyText-edge-cases.html", 14),
            ("CSSKeyframeRule-keyText.html", 11),
            ("CSSKeyframeRule.html", 2),
            ("CSSKeyframesRule-appendRule-invalid.html", 4),
            ("CSSKeyframesRule-appendRule-multiple.html", 2),
            ("CSSKeyframesRule-deleteRule-detach.html", 2),
            ("CSSKeyframesRule-indexed-getter.html", 6),
            ("CSSKeyframesRule.html", 2),
            ("CSSNamespaceRule.html", 1),
        ],
        &[],
        52,
    );
}

#[test]
fn css_effect_events_wpt() {
    run_wpt(
        "css-effect-events",
        &[
            ("animation-iteration-event-001.html", 1),
            ("animation-iteration-event-002.html", 1),
            ("animationevent-interface.html", 42),
            ("animationevent-pseudoelement.html", 1),
            ("animationevent-types.html", 3),
            ("events-008.html", 3),
            ("transition-behavior-events.html", 2),
            ("transitioncancel-001.html", 1),
            ("transitionevent-interface.html", 42),
        ],
        &["animationevent-interface.js"],
        96,
    );
}

#[test]
fn playback_wpt() {
    run_wpt(
        "css-animation-playback",
        &[
            ("CSSAnimation-animationName.tentative.html", 3),
            ("CSSAnimation-finished.tentative.html", 3),
            ("CSSAnimation-getCurrentTime.tentative.html", 2),
            ("CSSAnimation-id.tentative.html", 1),
            ("CSSAnimation-startTime.tentative.html", 3),
        ],
        &["support/testcommon.js"],
        12,
    );
    run_wpt(
        "css-transition-playback",
        &[
            ("CSSTransition-finished.tentative.html", 1),
            ("CSSTransition-transitionProperty.tentative.html", 1),
        ],
        &["support/helper.js"],
        2,
    );
}

#[test]
fn effect_timing_wpt() {
    run_wpt(
        "effect-timing",
        &[
            ("active-time.html", 14),
            ("local-time.html", 2),
            ("phases-and-states.html", 11),
            ("current-iteration.html", 51),
            ("simple-iteration-progress.html", 49),
            ("updateTiming.html", 68),
        ],
        &[
            "../../testcommon.js",
            "../../resources/effect-tests.js",
            "../../resources/easing-tests.js",
            "../../resources/timing-tests.js",
        ],
        195,
    );
}

#[test]
fn effect_timing_chromium_baseline() {
    let html =
        include_str!("../../script/tests/upstream/effect-timing-baseline/getComputedTiming.html");
    let (_, body) = html.split_once("<script>").unwrap();
    let (source, _) = body.split_once("</script>").unwrap();
    super::events::check_baseline(
        source,
        41,
        include_str!(
            "../../script/tests/upstream/effect-timing-baseline/getComputedTiming-expected.txt"
        ),
    );
}

#[test]
fn effect_frames_wpt() {
    run_wpt(
        "effect-frames",
        &[
            ("composite.html", 4),
            ("constructor.html", 175),
            ("copy-constructor.html", 5),
            ("getKeyframes.html", 1),
            ("processing-a-keyframes-argument-001.html", 73),
            ("processing-a-keyframes-argument-002.html", 7),
            ("setKeyframes.html", 80),
        ],
        &[
            "../../testcommon.js",
            "../../resources/easing-tests.js",
            "../../resources/keyframe-tests.js",
            "../../resources/keyframe-utils.js",
        ],
        345,
    );
}

#[test]
fn animation_control_wpt() {
    run_wpt(
        "animation-control",
        &[
            ("cancel.html", 4),
            ("copy-constructor-revert-layer.html", 2),
            ("id.html", 2),
            ("oncancel.html", 1),
            ("overallProgress.html", 6),
        ],
        &["../../testcommon.js"],
        15,
    );
}

#[test]
fn animation_notifications_wpt() {
    run_wpt(
        "animation-notifications",
        &[
            ("finished.html", 22),
            ("onfinish.html", 7),
            ("pause.html", 5),
            ("pending.html", 4),
            ("ready.html", 4),
        ],
        &["../../testcommon.js"],
        42,
    );
}

#[test]
fn animation_association_wpt() {
    run_wpt(
        "animation-association",
        &[("effect.html", 2)],
        &["../../testcommon.js"],
        2,
    );
}

#[test]
fn animation_playback_rates_wpt() {
    run_wpt(
        "animation-rates",
        &[
            ("play.html", 1),
            ("playing-an-animation.html", 13),
            ("reversing-an-animation.html", 18),
            ("finish-promise-after-reverse-delay.html", 1),
            ("setting-the-playback-rate-of-an-animation.html", 8),
            (
                "seamlessly-updating-the-playback-rate-of-an-animation.html",
                10,
            ),
            ("setting-the-target-effect-of-an-animation.html", 7),
            ("setting-the-timeline-of-an-animation.html", 16),
        ],
        &["../../testcommon.js"],
        74,
    );
}

#[test]
fn animation_seek_wpt() {
    run_wpt(
        "animation-seek",
        &[
            ("canceling-an-animation.html", 8),
            ("finishing-an-animation.html", 21),
            ("pausing-an-animation.html", 6),
            ("play-states.html", 16),
            ("setting-the-current-time-of-an-animation.html", 10),
            ("setting-the-start-time-of-an-animation.html", 13),
            ("the-current-time-of-an-animation.html", 5),
            ("updating-the-finished-state.html", 27),
        ],
        &["../../testcommon.js", "../../resources/timing-override.js"],
        106,
    );
}

#[test]
fn css_typed_units_wpt() {
    run_wpt(
        "css-typed-units",
        &[
            ("cssUnitValue-value.html", 1),
            ("cssUnitValue.html", 36),
            ("factory-absolute-length.html", 7),
            ("factory-duration.html", 2),
            ("factory-font-relative-length.html", 12),
            ("factory-frequency.html", 2),
            ("numeric-factory.tentative.html", 34),
        ],
        &["../../resources/testhelper.js"],
        94,
    );
}

#[test]
fn css_typed_math_wpt() {
    run_wpt(
        "css-typed-math",
        &[
            ("add-two-types.tentative.any.js", 28),
            ("arithmetic.tentative.any.js", 67),
            ("create-a-type.tentative.any.js", 8),
            ("cssMathInvert-type.any.js", 3),
            ("cssMathNegate-type.any.js", 2),
            ("cssMathValue.tentative.html", 23),
            ("cssnumericvalue-multiply-two-types.tentative.any.js", 7),
            ("equals.tentative.html", 11),
            ("parse.tentative.html", 22),
            ("to.tentative.any.js", 19),
            ("toSum.tentative.html", 11),
        ],
        &["../../resources/testhelper.js"],
        201,
    );
}

// Typed OM style maps and values.
#[test]
fn css_typed_computed_wpt() {
    run_wpt(
        "css-typed-computed",
        &[
            ("computed.tentative.html", 7),
            ("get-auto-min-size.html", 6),
            ("get-disconnected-element.html", 1),
            ("get-invalid.html", 1),
            ("get-position.html", 2),
            ("get-shorthand.html", 2),
            ("get.html", 6),
            ("getAll-shorthand.html", 2),
            ("getAll.tentative.html", 6),
            ("has.tentative.html", 7),
            ("iterable.tentative.html", 5),
        ],
        &[],
        45,
    );
}
#[test]
fn css_typed_declared_wpt() {
    run_wpt(
        "css-typed-declared",
        &[
            ("append.tentative.html", 14),
            ("clear.html", 3),
            ("declared.tentative.html", 7),
            ("delete-invalid.html", 1),
            ("delete-shorthand.html", 3),
            ("delete.html", 5),
            ("get-invalid.html", 1),
            ("get-shorthand.html", 2),
            ("get.html", 7),
            ("getAll-shorthand.html", 2),
            ("getAll.tentative.html", 7),
            ("has.tentative.html", 9),
            ("iterable.tentative.html", 5),
            ("set-shorthand.html", 4),
            ("set.tentative.html", 15),
        ],
        &[],
        85,
    );
}
#[test]
fn css_typed_inline_wpt() {
    run_wpt(
        "css-typed-inline",
        &[
            ("append.tentative.html", 14),
            ("clear.html", 3),
            ("delete-invalid.html", 1),
            ("delete-shorthand.html", 3),
            ("delete.html", 5),
            ("get-invalid.html", 1),
            ("get-shorthand.html", 3),
            ("get.html", 7),
            ("getAll-shorthand.html", 2),
            ("getAll.tentative.html", 7),
            ("has.tentative.html", 8),
            ("iterable.tentative.html", 5),
            ("set-shorthand.html", 4),
            ("set.tentative.html", 15),
        ],
        &[],
        78,
    );
}
#[test]
fn css_typed_parsing_wpt() {
    run_wpt(
        "css-typed-parsing",
        &[
            ("cssKeywordValue-invalid.any.js", 1),
            ("cssKeywordValue-value.any.js", 6),
            ("cssKeywordValue.any.js", 5),
            ("cssUnparsedValue-empty.any.js", 1),
            ("cssUnparsedValue-indexed-getter-setter.html", 6),
            ("cssUnparsedValue-iterable.html", 2),
            ("cssUnparsedValue-length.html", 4),
            ("cssUnparsedValue.html", 4),
            ("cssVariableReferenceValue-invalid.html", 2),
            ("cssVariableReferenceValue-variable.html", 3),
            ("cssVariableReferenceValue.html", 3),
            ("parse-calc-expressions.html", 2),
            ("parse-invalid.html", 5),
            ("parse.html", 5),
            ("parseAll-invalid.html", 6),
            ("parseAll.html", 5),
        ],
        &[],
        60,
    );
}
#[test]
fn css_typed_serialization_wpt() {
    run_wpt(
        "css-typed-serialization",
        &[
            ("cssKeywordValue.tentative.html", 4),
            ("cssMathValue.tentative.html", 25),
            ("cssUnitValue.tentative.html", 6),
            ("cssUnparsedValue.html", 6),
        ],
        &[],
        41,
    );
}

#[test]
fn css_typed_map_crash_regressions() {
    for name in [
        "get-border-shorthand-crash.html",
        "getAll-disconnected-element-crash.html",
    ] {
        let output = std::process::Command::new(super::binary())
            .env("PATH", "")
            .env_remove("DISPLAY")
            .args(["--headless", "--virtual-time-budget=0", "--file"])
            .arg(format!("script/tests/upstream/css-typed-crash/{name}"))
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{name} {output:?}",
            output = output.stderr
        );
        assert!(
            text.to_ascii_lowercase().contains("pass if no crash"),
            "{name} {text}"
        );
    }
}

#[test]
fn custom_elements_wpt() {
    run_wpt(
        "custom-elements",
        &[
            ("CustomElementRegistry-getName.html", 4),
            ("Document-createElement-customized-builtins.html", 4),
            ("Document-createElementNS-customized-builtins.html", 3),
            ("Document-createElementNS-prefix-timing.html", 3),
            ("Document-createElementNS.html", 4),
            ("HTMLElement-constructor-customized-builtins.html", 2),
            ("HTMLElement-constructor.html", 12),
            ("attribute-changed-callback.html", 13),
            ("connected-callbacks-template.html", 1),
            ("reaction-timing.html", 3),
        ],
        &["resources/custom-elements-helpers.js"],
        49,
    );
}

#[test]
fn custom_elements_style_wpt() {
    run_wpt(
        "custom-elements-style",
        &[("attribute-changed-callback.html", 10)],
        &[],
        10,
    );
}

#[test]
fn custom_elements_when_defined_reentry() {
    let output = std::process::Command::new(super::binary())
        .env("PATH", "")
        .env_remove("DISPLAY")
        .args([
            "--headless",
            "--virtual-time-budget=0",
            "--file",
            "script/tests/upstream/custom-elements-crash/when-defined-reentry-crash.html",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("Test passes if it does not crash.")
    );
}
