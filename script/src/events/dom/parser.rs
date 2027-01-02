// Element::SetInnerHTMLInternal / SetOuterHTMLInternal, DocumentFragment
// and DOMParser. Only publish parsed nodes once the fragment is complete.
use super::*;
use html5ever::{
    Attribute as Attr, QualName, ns,
    tendril::{StrTendril, TendrilSink},
    tree_builder::{ElementFlags, NodeOrText, QuirksMode, TreeSink},
};
use std::{borrow::Cow, cell::RefCell};

#[derive(Clone)]
struct Handle {
    node: JsObject,
    name: QualName,
}
fn html(tag: &str) -> QualName {
    QualName::new(None, ns!(html), tag.into())
}
impl Handle {
    fn other(node: JsObject) -> Self {
        Self {
            node,
            name: html(""),
        }
    }
}
struct Sink<'a> {
    document: Handle,
    owner: JsObject,
    cx: RefCell<&'a mut Context>,
}
fn detach(child: &JsObject) {
    if let Some(p) = parent(child) {
        update(&p, |n| n.children.retain(|c| c != child));
        child.downcast_mut::<Target>().unwrap().parent = None;
    }
}
impl Sink<'_> {
    fn insert(&self, p: &JsObject, before: Option<&JsObject>, child: NodeOrText<Handle>) {
        let new = match child {
            NodeOrText::AppendNode(h) => {
                detach(&h.node);
                h.node
            }
            NodeOrText::AppendText(s) => {
                let prev = match before {
                    Some(b) => sibling(b, false, false),
                    None => get(p, |n| n.children.last().cloned()),
                };
                if let Some(t) = prev.filter(|t| kind(t) == 3) {
                    update(&t, |n| {
                        n.text =
                            JsString::concat(n.text.as_str(), JsString::from(s.as_ref()).as_str())
                    });
                    return;
                }
                chars(
                    3,
                    JsString::from(s.as_ref()),
                    Some(self.owner.clone()),
                    &mut self.cx.borrow_mut(),
                )
            }
        };
        new.downcast_mut::<Target>().unwrap().parent = Some(p.clone());
        update(p, |n| {
            let i = before
                .and_then(|b| n.children.iter().position(|c| c == b))
                .unwrap_or(n.children.len());
            n.children.insert(i, new);
        })
    }
}
impl TreeSink for Sink<'_> {
    type Handle = Handle;
    type Output = JsObject;
    type ElemName<'a>
        = &'a QualName
    where
        Self: 'a;
    fn get_document(&self) -> Handle {
        self.document.clone()
    }
    fn finish(self) -> JsObject {
        self.document.node
    }
    fn elem_name<'a>(&'a self, h: &'a Handle) -> Self::ElemName<'a> {
        &h.name
    }
    fn parse_error(&self, _: Cow<'static, str>) {}
    fn set_quirks_mode(&self, mode: QuirksMode) {
        if kind(&self.document.node) == 9 {
            update(&self.document.node, |n| {
                n.quirks = mode == QuirksMode::Quirks
            });
        }
    }
    fn create_element(&self, name: QualName, attrs: Vec<Attr>, _: ElementFlags) -> Handle {
        let node = element_ns(
            &name.ns,
            &name.local,
            Some(self.owner.clone()),
            &mut self.cx.borrow_mut(),
        );
        if &*name.local == "script" {
            update(&node, |n| n.started = true);
        }
        let h = Handle { node, name };
        self.add_attrs_if_missing(&h, attrs);
        h
    }
    fn add_attrs_if_missing(&self, h: &Handle, attrs: Vec<Attr>) {
        for a in attrs {
            let q = a.name.prefix.as_ref().map_or_else(
                || a.name.local.to_string(),
                |p| format!("{p}:{}", a.name.local),
            );
            attributes::parsed(
                &h.node,
                a.name.ns.to_string(),
                q,
                JsString::from(a.value.as_ref()),
            );
        }
    }
    fn create_comment(&self, s: StrTendril) -> Handle {
        Handle::other(chars(
            8,
            JsString::from(s.as_ref()),
            Some(self.owner.clone()),
            &mut self.cx.borrow_mut(),
        ))
    }
    fn create_pi(&self, target: StrTendril, s: StrTendril) -> Handle {
        Handle::other(make(
            7,
            &target,
            JsString::from(s.as_ref()),
            Some(self.owner.clone()),
            &mut self.cx.borrow_mut(),
        ))
    }
    fn append_doctype_to_document(&self, name: StrTendril, _: StrTendril, _: StrTendril) {
        let d = make(
            10,
            &name,
            JsString::default(),
            Some(self.owner.clone()),
            &mut self.cx.borrow_mut(),
        );
        edit::link(&self.document.node, &d)
    }
    fn append(&self, p: &Handle, c: NodeOrText<Handle>) {
        self.insert(&p.node, None, c)
    }
    fn append_before_sibling(&self, b: &Handle, c: NodeOrText<Handle>) {
        if let Some(p) = parent(&b.node) {
            self.insert(&p, Some(&b.node), c)
        }
    }
    fn append_based_on_parent_node(&self, h: &Handle, prev: &Handle, c: NodeOrText<Handle>) {
        if parent(&h.node).is_some() {
            self.append_before_sibling(h, c)
        } else {
            self.append(prev, c)
        }
    }
    fn remove_from_parent(&self, h: &Handle) {
        detach(&h.node)
    }
    fn reparent_children(&self, h: &Handle, p: &Handle) {
        for child in update(&h.node, |n| std::mem::take(&mut n.children)) {
            edit::link(&p.node, &child)
        }
    }
    fn get_template_contents(&self, h: &Handle) -> Handle {
        Handle::other(contents(&h.node, &mut self.cx.borrow_mut()))
    }
    fn same_node(&self, a: &Handle, b: &Handle) -> bool {
        a.node == b.node
    }
}

pub(super) fn contents(o: &JsObject, cx: &mut Context) -> JsObject {
    if !get(o, |n| n.name == "TEMPLATE") {
        return o.clone();
    }
    if let Some(fragment) = get(o, |n| n.content.clone()) {
        return fragment;
    }
    let fragment = chars(11, JsString::default(), owner(o), cx);
    update(o, |n| n.content = Some(fragment.clone()));
    fragment
}

// Blink ContextNodeForInsertion and Element::InsertAdjacentHTMLInternal.
// Parse against the target's parent for the outside positions. No implicit
// shadow roots are created by insertAdjacentHTML.
pub(super) fn adjacent(
    o: &JsObject,
    name: &str,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    if kind(o) != 1 {
        return Err(invalid("Expected Element"));
    }
    let position = required(args, 0)?
        .to_string(cx)?
        .to_std_string_lossy()
        .to_ascii_lowercase();
    let value = required(args, 1)?;
    let element = if name == "insertAdjacentElement" {
        let el = node(value)?;
        if kind(&el) != 1 {
            return Err(invalid("Expected Element"));
        }
        Some(el)
    } else {
        None
    };
    let text = if element.is_none() {
        Some(value.to_string(cx)?)
    } else {
        None
    };
    let markup = name == "insertAdjacentHTML";
    let (p, anchor) = match position.as_str() {
        "beforebegin" | "afterend" => {
            let container = parent(o);
            if markup && container.as_ref().is_none_or(|p| kind(p) == 9) {
                return Err(event::exception("NoModificationAllowedError", cx)?);
            }
            let Some(p) = container else {
                return Ok(if element.is_some() {
                    JsValue::null()
                } else {
                    JsValue::undefined()
                });
            };
            let anchor = if position == "beforebegin" {
                Some(o.clone())
            } else {
                sibling(o, true, false)
            };
            (p, anchor)
        }
        "afterbegin" => (o.clone(), children(o).first().cloned()),
        "beforeend" => (o.clone(), None),
        _ => return Err(event::exception("SyntaxError", cx)?),
    };
    let mut returned = JsValue::undefined();
    let nodes = if let Some(el) = element {
        returned = el.clone().into();
        vec![el]
    } else if markup {
        parse_nodes(&p, text.as_ref().unwrap(), true, cx)?
    } else {
        vec![chars(3, text.unwrap(), owner(o), cx)]
    };
    edit::splice(&p, nodes, anchor, None, false, cx)?;
    Ok(returned)
}

fn parse_nodes(
    p: &JsObject,
    text: &JsString,
    adjacent: bool,
    cx: &mut Context,
) -> JsResult<Vec<JsObject>> {
    let context = if kind(p) == 11 || (adjacent && select::tag(p, "HTML")) {
        html("body")
    } else {
        get(p, |n| {
            let local = n.local_name().to_std_string_lossy();
            let ns = n
                .namespace
                .clone()
                .unwrap_or_default()
                .to_std_string_lossy();
            QualName::new(None, ns.as_str().into(), local.as_str().into())
        })
    };
    let doc = owner(p).ok_or_else(|| invalid("Missing owner document"))?;
    let root = chars(11, JsString::default(), Some(doc.clone()), cx);
    let sink = Sink {
        document: Handle::other(root),
        owner: doc,
        cx: RefCell::new(cx),
    };
    let parsed = html5ever::parse_fragment(sink, Default::default(), context, vec![], true)
        .one(text.to_std_string_lossy());
    select::parsed(&descendants(&parsed).collect::<Vec<_>>());
    let nodes = if let Some(html) = children(&parsed).first() {
        let nodes = update(html, |n| std::mem::take(&mut n.children));
        for c in &nodes {
            c.downcast_mut::<Target>().unwrap().parent = None
        }
        nodes
    } else {
        Vec::new()
    };
    Ok(nodes)
}

pub(super) fn replace(
    o: &JsObject,
    outer: bool,
    text: &JsString,
    cx: &mut Context,
) -> JsResult<()> {
    let p = if outer {
        let Some(p) = parent(o) else { return Ok(()) };
        if kind(&p) == 9 {
            return Err(event::exception("NoModificationAllowedError", cx)?);
        }
        p
    } else {
        o.clone()
    };
    let nodes = parse_nodes(&p, text, false, cx)?;
    // Fragment parsing queues upgrades even in a detached element.
    // A connected parent already schedules them through splice.
    let pending = if custom::active(cx)
        && !shadow::connected(&p)
        && get(&p, |n| n.local_name() != "template")
        && owner(&p)
            == cx
                .global_object()
                .get(js_string!("document"), cx)?
                .as_object()
    {
        nodes.clone()
    } else {
        Vec::new()
    };
    if outer {
        let prev = sibling(o, false, false);
        let next = sibling(o, true, false);
        edit::splice(&p, nodes, Some(o.clone()), Some(o.clone()), false, cx)?;
        if let Some(left) = next.and_then(|c| sibling(&c, false, false)) {
            edit::merge_next(&left, cx)?;
        }
        if let Some(prev) = prev {
            edit::merge_next(&prev, cx)?;
        }
    } else {
        edit::replace_all(&contents(&p, cx), nodes, cx)?;
    }
    for root in pending {
        custom::upgrade_tree(&root, cx);
    }
    Ok(())
}

#[derive(Trace, Finalize, JsData)]
struct Parser;
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Parser>()
}
impl Class for Parser {
    const NAME: &'static str = "DOMParser";
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Ok(Self)
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.method(
            js_string!("parseFromString"),
            2,
            NativeFunction::from_fn_ptr(|this, args, cx| {
                if !this.as_object().is_some_and(|o| o.is::<Parser>()) {
                    return Err(invalid("Expected DOMParser"));
                }
                let input = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
                let mime = required(args, 1)?.to_string(cx)?.to_std_string_lossy();
                let doc = document(cx).build();
                doc.downcast_mut::<Target>().unwrap().parent = None;
                update(&doc, |n| n.mime = Some(JsString::from(mime.as_str())));
                match mime.as_str() {
                    "text/html" => {
                        let sink = Sink {
                            document: Handle::other(doc.clone()),
                            owner: doc.clone(),
                            cx: RefCell::new(cx),
                        };
                        let mut opts = html5ever::ParseOpts::default();
                        opts.tree_builder.scripting_enabled = false;
                        html5ever::parse_document(sink, opts).one(input);
                        select::parsed(&descendants(&doc).collect::<Vec<_>>());
                    }
                    "text/xml" | "application/xml" | "image/svg+xml" | "application/xhtml+xml" => {
                        bind(&doc, &[("createCDATASection", 1)], &[], cx)?;
                        xml(&doc, &input, cx);
                    }
                    _ => return Err(invalid("Unsupported parser type")),
                }
                Ok(doc.into())
            }),
        );
        Ok(())
    }
}
// roxmltree disables DTDs by default. No entity or resource fetches.
fn xml(doc: &JsObject, input: &str, cx: &mut Context) {
    update(doc, |n| n.xml = true);
    let parsed = match roxmltree::Document::parse(input) {
        Ok(parsed) => parsed,
        Err(error) => {
            let e = make(1, "parsererror", JsString::default(), Some(doc.clone()), cx);
            edit::link(doc, &e);
            edit::link(
                &e,
                &chars(3, JsString::from(error.to_string()), Some(doc.clone()), cx),
            );
            return;
        }
    };
    let mut stack = vec![(doc.clone(), parsed.root())];
    while let Some((parent, n)) = stack.pop() {
        for child in n.children() {
            let owner = Some(doc.clone());
            let o = match child.node_type() {
                roxmltree::NodeType::Root => continue,
                roxmltree::NodeType::Text => chars(
                    3,
                    JsString::from(child.text().unwrap_or_default()),
                    owner,
                    cx,
                ),
                roxmltree::NodeType::Comment => chars(
                    8,
                    JsString::from(child.text().unwrap_or_default()),
                    owner,
                    cx,
                ),
                roxmltree::NodeType::PI => {
                    let pi = child.pi().unwrap();
                    make(
                        7,
                        pi.target,
                        JsString::from(pi.value.unwrap_or_default()),
                        owner,
                        cx,
                    )
                }
                roxmltree::NodeType::Element => {
                    let tag = child.tag_name();
                    // roxmltree stores expanded names. Read the original prefix
                    // from this element's opening tag, including namespace aliases.
                    let raw = &input[child.range().start + 1..child.range().end];
                    let qualified = raw
                        .split([' ', '\t', '\n', '\r', '/', '>'])
                        .next()
                        .unwrap_or(tag.name());
                    let o = element_ns(tag.namespace().unwrap_or(""), qualified, owner, cx);
                    for attr in child.attributes() {
                        set_attr(&o, attr.name().into(), Some(JsString::from(attr.value())))
                    }
                    stack.push((o.clone(), child));
                    o
                }
            };
            edit::link(&parent, &o);
        }
    }
}
