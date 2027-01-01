use super::events::window_script;

#[test]
fn upstream_url_bindings() {
    super::events::run_wpt(
        "url",
        &[
            ("url-statics-parse.any.js", 8),
            ("url-statics-canparse.any.js", 8),
            ("url-tojson.any.js", 1),
            ("url-setters-stripping.any.js", 260),
            ("url-searchparams.any.js", 4),
            ("urlsearchparams-append.any.js", 4),
            ("urlsearchparams-constructor.any.js", 27),
            ("urlsearchparams-foreach.any.js", 6),
            ("urlsearchparams-get.any.js", 2),
            ("urlsearchparams-getall.any.js", 2),
            ("urlsearchparams-has.any.js", 4),
            ("urlsearchparams-set.any.js", 2),
            ("urlsearchparams-size.any.js", 4),
            ("urlsearchparams-sort.any.js", 17),
            ("urlsearchparams-stringifier.any.js", 14),
        ],
        &[
            "urlsearchparams-delete.any.js",
            "urlsearchparams-delete.any-expected.txt",
        ],
        363,
    );
}

/// The pinned Chromium baseline still fails two WPT assertions on trailing
/// spaces in opaque paths. Compare both the exact messages and the count.
#[test]
fn upstream_deletion_matches_chromium_baseline() {
    let source = include_str!("../../script/tests/upstream/url/urlsearchparams-delete.any.js");
    super::events::check_baseline(
        source,
        8,
        include_str!("../../script/tests/upstream/url/urlsearchparams-delete.any-expected.txt"),
    );
}

#[test]
fn live_bindings_and_conversions() {
    let source = r#"
    test(() => {
        const url = new URL("https://example.org/?a=1");
        const p = url.searchParams;
        p.append({toString() { url.search = "?b=2"; return "이름"; }}, "값 +");
        assert_equals(url.search, "?b=2&%EC%9D%B4%EB%A6%84=%EA%B0%92+%2B");
        const it = p.keys();
        assert_equals(it.next().value, "b");
        url.href = "https://example.org/?x=3&y=4";
        assert_equals(p, url.searchParams);
        assert_equals(it.next().value, "y");
        assert_array_equals([...p.values()], ["3","4"]);
        assert_throws_js(TypeError, () => { url.href = "http://["; });
        assert_equals(String(p), "x=3&y=4");
    }, "Reentrant conversion and live iteration across URL changes");
    test(() => {
        let reads = 0;
        const input = {get [Symbol.iterator]() {
            ++reads;
            return function* () { yield ["a",1]; yield ["a",2]; };
        }};
        const p = new URLSearchParams(input);
        assert_equals(reads, 1);
        assert_array_equals(p.getAll("a"), ["1","2"]);
        assert_equals(String(new URLSearchParams(new Map(p))), "a=2");
        assert_equals(String(new URLSearchParams({"\ud800":1,"\udfff":2})), "%EF%BF%BD=2");
        let closed = false;
        function* broken() { try { yield [Symbol(),1]; } finally { closed = true; } }
        assert_throws_js(TypeError, () => new URLSearchParams(broken()));
        assert_true(closed);
    }, "Sequence and record conversion");
    test(() => {
        const f = new FormData();
        f.append("q","a b");
        const p = new URLSearchParams(f);
        f.set("q","a+c");
        assert_equals(String(p), "q=a+b");
        assert_equals(String(new URLSearchParams(f)), "q=a%2Bc");
        assert_throws_js(TypeError, () => f.append("a","b","name"));
        assert_throws_js(TypeError, () => f.get.call(p,"q"));
        assert_throws_js(TypeError, () => p.get.call(f,"q"));
    }, "FormData snapshot and distinct interface brands");
    test(() => {
        const e = new DOMException("message","AbortError");
        assert_true(e instanceof Error);
        assert_equals(e.code, DOMException.ABORT_ERR);
        assert_equals(e.code, 20);
        assert_equals(String(e), "AbortError: message");
        assert_equals(Object.prototype.toString.call(e), "[object DOMException]");
        assert_equals(new DOMException("","").code, 0);
        assert_throws_js(TypeError, () => DOMException.prototype.message);
    }, "DOMException legacy codes and brand");
    "#;
    let result: serde_json::Value = serde_json::from_str(&window_script(source)).unwrap();
    assert_eq!(
        result,
        serde_json::json!({"status":0,"count":4,"failures":[]})
    );
}

#[test]
fn route_example_updates_and_resets() {
    let page = include_str!("../../examples/query.html");
    let test = page.replace(
        "</html>",
        r#"<script>
        const output = document.createElement('p');
        for (const id of ["book","cafe","park","river","cafe","reset"]) {
            document.getElementById(id).click();
            output.textContent += "[" + document.getElementById("address").textContent + "]";
        }
        document.body.appendChild(output);
    </script></html>"#,
    );
    let result = super::parser::run("query", &test);
    let expected = [
        "?via=park&via=river",
        "?via=park&via=river&via=cafe",
        "?via=river&via=cafe",
        "?via=cafe",
        "",
        "?via=park&via=book&via=river",
    ]
    .map(|query| format!("[https://walk.example/seoul{query}]"))
    .join("");
    assert!(result.contains(&expected), "{result}");
}
