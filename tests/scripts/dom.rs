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
    ];
    run_wpt(
        "dom-nodes",
        cases,
        &[
            "ChildNode-remove.js",
            "pre-insertion-validation-hierarchy.js",
            "pre-insertion-validation-notfound.js",
        ],
        369,
    );
}
