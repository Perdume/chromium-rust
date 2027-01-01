use super::{binary, events::run_wpt};
use std::{fs, process::Command};

#[test]
fn upstream_script_element() {
    let cases = &[
        ("emptyish-script-elements.html", 7),
        ("historical.html", 6),
        ("nomodule-reflect.html", 10),
        ("nomodule-set-on-inline-classic-scripts.html", 4),
        ("remove-src-attr-prepare-a-script.html", 1),
        ("script-for-event.html", 18),
        ("script-supports.html", 5),
        ("script-text.html", 6),
        ("script-type-and-language-empty.html", 4),
        ("script-type-and-language-js.html", 456),
        ("script-type-and-language-with-params.html", 3),
        ("script-type-whitespace.html", 5),
    ];
    run_wpt(
        "script-element",
        cases,
        &["resources/script-type-and-language-js.js"],
        525,
    );
}
pub(super) fn run(name: &str, html: &str) -> String {
    let dir = std::env::temp_dir().join(format!("rust-parser-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("page.html"), html).unwrap();
    fs::write(
        dir.join("fixture.mjs"),
        "window.loaded=true;export default 42;",
    )
    .unwrap();
    let out = Command::new(binary())
        .current_dir(&dir)
        .env("PATH", "")
        .env_remove("DISPLAY")
        .args(["--headless", "--file", "page.html"])
        .output()
        .unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[test]
fn nested_scripts_restore_current_script_and_preserve_identity() {
    let out = run(
        "nested",
        r#"<!doctype html><title>test</title><script id="head">
        const scripts=document.scripts;
        const seen=[document.currentScript.id,scripts.length,document.body===null];
        Promise.resolve().then(()=>seen.push(document.currentScript===null));
        </script><p id="out">initial</p><script id="outer">
        const out=document.getElementById("out"), t=out.firstChild;
        out.addEventListener("finish",()=>seen.push("event"));
        const inner=document.createElement("script");
        inner.id="inner"; inner.text="seen.push(document.currentScript.id,scripts.length)";
        document.body.appendChild(inner);
        document.head.appendChild(inner);
        document.head.appendChild(inner.cloneNode(true));
        const div=document.createElement("div");
        div.innerHTML="<script>seen.push('inert')<\/script>";
        document.body.appendChild(div);
        seen.push(document.currentScript.id,document.getElementById("later")===null);
        </script><span id="later"></span><script id="last">
        seen.push(t===out.firstChild,scripts===document.scripts,document.currentScript.id);
        out.dispatchEvent(new Event("finish"));
        window.onload=()=>{document.title=seen.join(" ");out.textContent=String(document.currentScript===null)};
        </script>"#,
    );
    assert_eq!(
        out,
        "head 1 true true inner 3 outer true true true last event\ntrue"
    );
}

#[test]
fn modules_are_deferred_scoped_and_cannot_import_files() {
    let out = run(
        "modules",
        r#"<!doctype html><title>pending</title>
        <script type=module nomodule>
        export const privateNumber=21;
        document.getElementById("result").textContent=privateNumber*2;
        log.push("first",document.currentScript===null,document.readyState,this===undefined);
        </script>
        <script>
        window.log=["classic"];window.loaded=false;
        import("./fixture.mjs").then(()=>log.push("read"),e=>log.push(e.name));
        document.addEventListener("DOMContentLoaded",()=>log.push("dom",typeof privateNumber));
        window.onload=()=>document.title=log.concat(loaded).join(" ");
        </script>
        <p id=result>pending</p>
        <script type=MoDuLe>log.push("second")</script>"#,
    );
    assert_eq!(
        out,
        "classic TypeError first true interactive true second dom undefined false\n42"
    );
}

#[test]
fn raw_text_comments_and_template_do_not_start_script_execution() {
    let out = run(
        "contexts",
        r#"<!doctype html><title>pending</title>
        <!-- <script>document.title='comment'</script> -->
        <style>/* <script>document.title='style'</script> */</style>
        <template><script>document.title='template'</script></template>
        <script>
        document.title=[document.title,document.scripts.length,document.body===null].join(" ");
        </script><p>complete</p>"#,
    );
    assert_eq!(out, "pending 1 true\ncomplete");
}

#[test]
fn observer_receives_parser_insertions_in_source_order() {
    let out = run(
        "order",
        r#"<!doctype html><title>pending</title><body><section><script>
        const records=[];
        const observer=new MutationObserver(changes=>{
            for(const c of changes) records.push(c.target.nodeName+"."+c.addedNodes[0].nodeName);
        });
        observer.observe(document.body,{subtree:true,childList:true});
        </script><b></b></section><p></p><script>observer.disconnect();document.title=records.join(" ");</script>"#,
    );
    assert_eq!(out, "SECTION.B BODY.P BODY.SCRIPT SCRIPT.#text");
}
