mod stream;
pub use stream::Stream;
// Blitz normally fetches src during tree insertion. Hold it until the img's
// picture siblings and the actual viewport are known; do not rewrite HTML text.
use blitz_dom::{BaseDocument, NodeId};
use blitz_html::DocumentHtmlParser;
use html5ever::{
    Attribute, ParseOpts, QualName, local_name, ns,
    tendril::{StrTendril, TendrilSink},
    tree_builder::{ElementFlags, NodeOrText, QuirksMode, TreeSink},
};
use std::{
    borrow::Cow,
    cell::{Ref, RefCell},
};

struct Sink<'m, 'doc> {
    inner: DocumentHtmlParser<'m, 'doc>,
    doctype: RefCell<Option<String>>,
    sources: RefCell<Vec<(NodeId, Attribute)>>,
}
pub fn parse(doc: &mut BaseDocument, source: &str, scripts: bool) -> Option<String> {
    let mut mutation = doc.mutate();
    let mut opts = ParseOpts::default();
    opts.tree_builder.drop_doctype = false;
    opts.tree_builder.scripting_enabled = scripts;
    let sink = Sink {
        inner: DocumentHtmlParser::new(&mut mutation),
        doctype: RefCell::default(),
        sources: RefCell::default(),
    };
    let (sources, doctype) = html5ever::parse_document(sink, opts).one(source);
    for (id, attr) in sources {
        if let Some(el) = mutation
            .doc
            .get_node_mut(id)
            .and_then(|n| n.element_data_mut())
        {
            el.attrs.set(attr.name, &attr.value);
        }
    }
    doctype
}

impl TreeSink for Sink<'_, '_> {
    type Handle = NodeId;
    type Output = (Vec<(NodeId, Attribute)>, Option<String>);
    type ElemName<'a>
        = Ref<'a, QualName>
    where
        Self: 'a;
    fn create_element(
        &self,
        name: QualName,
        mut attrs: Vec<Attribute>,
        flags: ElementFlags,
    ) -> NodeId {
        let src = if name.ns == ns!(html) && name.local == local_name!("img") {
            attrs
                .iter()
                .position(|a| a.name.ns == ns!() && a.name.local == local_name!("src"))
                .map(|i| attrs.remove(i))
        } else {
            None
        };
        let id = self.inner.create_element(name, attrs, flags);
        if let Some(attr) = src {
            self.sources.borrow_mut().push((id, attr))
        }
        id
    }
    fn finish(self) -> Self::Output {
        self.inner.finish();
        (self.sources.into_inner(), self.doctype.into_inner())
    }
    fn get_document(&self) -> NodeId {
        self.inner.get_document()
    }
    fn parse_error(&self, msg: Cow<'static, str>) {
        self.inner.parse_error(msg)
    }
    fn elem_name<'a>(&'a self, target: &'a NodeId) -> Self::ElemName<'a> {
        self.inner.elem_name(target)
    }
    fn create_comment(&self, text: StrTendril) -> NodeId {
        self.inner.create_comment(text)
    }
    fn create_pi(&self, target: StrTendril, data: StrTendril) -> NodeId {
        self.inner.create_pi(target, data)
    }
    fn append(&self, parent: &NodeId, child: NodeOrText<NodeId>) {
        self.inner.append(parent, child)
    }
    fn append_before_sibling(&self, sibling: &NodeId, child: NodeOrText<NodeId>) {
        self.inner.append_before_sibling(sibling, child)
    }
    fn append_based_on_parent_node(&self, el: &NodeId, prev: &NodeId, child: NodeOrText<NodeId>) {
        self.inner.append_based_on_parent_node(el, prev, child)
    }
    fn append_doctype_to_document(
        &self,
        name: StrTendril,
        _pub_id: StrTendril,
        _sys_id: StrTendril,
    ) {
        self.doctype.replace(Some(name.to_string()));
    }
    fn get_template_contents(&self, id: &NodeId) -> NodeId {
        self.inner.get_template_contents(id)
    }
    fn same_node(&self, a: &NodeId, b: &NodeId) -> bool {
        a == b
    }
    fn set_quirks_mode(&self, mode: QuirksMode) {
        self.inner.set_quirks_mode(mode)
    }
    fn add_attrs_if_missing(&self, id: &NodeId, attrs: Vec<Attribute>) {
        self.inner.add_attrs_if_missing(id, attrs)
    }
    fn remove_from_parent(&self, id: &NodeId) {
        self.inner.remove_from_parent(id)
    }
    fn reparent_children(&self, id: &NodeId, parent: &NodeId) {
        self.inner.reparent_children(id, parent)
    }
}
