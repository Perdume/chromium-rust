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
        560,
    );
}

#[test]
#[ignore = "Requires parser-blocking inline script execution and parser insertion records"]
fn parser_insertion_mutations() {
    super::events::run_cases(
        "dom-nodes",
        &[("MutationObserver-document.html", 4)],
        &["mutationobservers.js"],
        4,
    );
}
