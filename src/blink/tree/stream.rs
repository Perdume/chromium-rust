// HTMLDocumentParser::PumpTokenizer and RunScriptsForPausedTreeBuilder.
// Keep html5ever's tokenizer and stack of open elements across pauses. The
// renderer is only borrowed during commit, never across script execution.
use super::*;
use html5ever::TokenizerResult;
use std::cell::Cell;

#[derive(Clone)]
struct Handle {
    index: usize,
    line: u64,
    name: QualName,
}
enum Op {
    Element(QualName, Vec<Attribute>, ElementFlags),
    Comment(StrTendril),
    Pi(StrTendril, StrTendril),
    Template(usize),
    Append(usize, NodeOrText<Handle>),
    Before(usize, NodeOrText<Handle>),
    Foster(usize, usize, NodeOrText<Handle>),
    Doctype(StrTendril),
    Attrs(usize, Vec<Attribute>),
    Remove(usize),
    Reparent(usize, usize),
}
struct Staging {
    next: Cell<usize>,
    mode: Cell<QuirksMode>,
    line: Cell<u64>,
    ops: RefCell<Vec<Op>>,
}
fn anonymous(index: usize) -> Handle {
    Handle {
        index,
        line: 1,
        name: QualName::new(None, ns!(), local_name!("")),
    }
}
impl Staging {
    fn push(&self, op: Op) {
        self.ops.borrow_mut().push(op)
    }
    fn create(&self, op: Op) -> Handle {
        let index = self.next.get();
        self.next.set(index + 1);
        self.push(op);
        anonymous(index)
    }
}
impl TreeSink for Staging {
    type Handle = Handle;
    type Output = ();
    type ElemName<'a> = &'a QualName;
    fn finish(self) {}
    fn get_document(&self) -> Handle {
        anonymous(0)
    }
    fn parse_error(&self, _: Cow<'static, str>) {}
    fn set_current_line(&self, line: u64) {
        self.line.set(line);
    }
    fn set_quirks_mode(&self, mode: QuirksMode) {
        self.mode.set(mode);
    }
    fn same_node(&self, a: &Handle, b: &Handle) -> bool {
        a.index == b.index
    }
    fn elem_name<'a>(&'a self, h: &'a Handle) -> Self::ElemName<'a> {
        &h.name
    }
    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, flags: ElementFlags) -> Handle {
        let mut h = self.create(Op::Element(name.clone(), attrs, flags));
        h.line = self.line.get();
        h.name = name;
        h
    }
    fn create_comment(&self, s: StrTendril) -> Handle {
        self.create(Op::Comment(s))
    }
    fn create_pi(&self, t: StrTendril, s: StrTendril) -> Handle {
        self.create(Op::Pi(t, s))
    }
    fn append(&self, p: &Handle, c: NodeOrText<Handle>) {
        self.push(Op::Append(p.index, c))
    }
    fn append_before_sibling(&self, s: &Handle, c: NodeOrText<Handle>) {
        self.push(Op::Before(s.index, c))
    }
    fn append_based_on_parent_node(&self, h: &Handle, p: &Handle, c: NodeOrText<Handle>) {
        self.push(Op::Foster(h.index, p.index, c))
    }
    fn append_doctype_to_document(&self, name: StrTendril, _: StrTendril, _: StrTendril) {
        self.push(Op::Doctype(name))
    }
    fn get_template_contents(&self, h: &Handle) -> Handle {
        self.create(Op::Template(h.index))
    }
    fn add_attrs_if_missing(&self, h: &Handle, a: Vec<Attribute>) {
        self.push(Op::Attrs(h.index, a))
    }
    fn remove_from_parent(&self, h: &Handle) {
        self.push(Op::Remove(h.index))
    }
    fn reparent_children(&self, h: &Handle, p: &Handle) {
        self.push(Op::Reparent(h.index, p.index))
    }
}

pub struct Stream {
    parser: html5ever::Parser<Staging>,
    ids: Vec<NodeId>,
    pub(crate) meta: Vec<NodeId>,
}
fn child(ids: &[NodeId], value: NodeOrText<Handle>) -> NodeOrText<NodeId> {
    match value {
        NodeOrText::AppendText(s) => NodeOrText::AppendText(s),
        NodeOrText::AppendNode(h) => NodeOrText::AppendNode(ids[h.index]),
    }
}
impl Stream {
    pub(crate) fn quirks(&self) -> bool {
        self.parser.tokenizer.sink.sink.mode.get() == QuirksMode::Quirks
    }

    pub fn new(doc: &BaseDocument, source: &str) -> Self {
        let mut opts = ParseOpts::default();
        opts.tree_builder.drop_doctype = false;
        opts.tree_builder.scripting_enabled = true;
        let parser = html5ever::parse_document(
            Staging {
                next: Cell::new(1),
                mode: Cell::new(QuirksMode::NoQuirks),
                line: Cell::new(1),
                ops: RefCell::new(Vec::new()),
            },
            opts,
        );
        parser.input_buffer.push_back(StrTendril::from(source));
        Self {
            parser,
            ids: vec![doc.root_node().id],
            meta: Vec::new(),
        }
    }

    // html5ever's high-level TendrilSink consumes Script notifications.
    // Drive the tokenizer directly so escaped end tags and raw-text
    // contexts are classified by the HTML state machine.
    pub fn advance(
        &mut self,
        doc: &mut BaseDocument,
        doctype: &mut Option<String>,
        order: &mut std::collections::HashMap<NodeId, usize>,
    ) -> Option<(NodeId, u64)> {
        let script = loop {
            match self.parser.tokenizer.feed(&self.parser.input_buffer) {
                TokenizerResult::Script(h) => break Some((h.index, h.line)),
                TokenizerResult::EncodingIndicator(_) => continue, // decoded before parsing
                TokenizerResult::Done => {
                    self.parser.tokenizer.end();
                    break None;
                }
            }
        };
        let mut mutation = doc.mutate();
        let sink = Sink {
            inner: DocumentHtmlParser::new(&mut mutation),
            doctype: RefCell::default(),
            sources: RefCell::default(),
        };
        sink.set_quirks_mode(self.parser.tokenizer.sink.sink.mode.get());
        let ids = &mut self.ids;
        for op in self.parser.tokenizer.sink.sink.ops.borrow_mut().drain(..) {
            match op {
                Op::Element(name, attrs, flags) => {
                    let meta = name.ns == ns!(html) && name.local == local_name!("meta");
                    let id = sink.create_element(name, attrs, flags);
                    if meta {
                        self.meta.push(id);
                    }
                    ids.push(id)
                }
                Op::Comment(s) => ids.push(sink.create_comment(s)),
                Op::Pi(t, s) => ids.push(sink.create_pi(t, s)),
                Op::Template(i) => ids.push(sink.get_template_contents(&ids[i])),
                Op::Append(i, c) => {
                    let rank = order.len();
                    order.entry(ids[i]).or_insert(rank);
                    sink.append(&ids[i], child(ids, c))
                }
                Op::Before(i, c) => sink.append_before_sibling(&ids[i], child(ids, c)),
                Op::Foster(i, j, c) => {
                    sink.append_based_on_parent_node(&ids[i], &ids[j], child(ids, c))
                }
                Op::Doctype(name) => *doctype = Some(name.to_string()),
                Op::Attrs(i, attrs) => sink.add_attrs_if_missing(&ids[i], attrs),
                Op::Remove(i) => sink.remove_from_parent(&ids[i]),
                Op::Reparent(i, j) => sink.reparent_children(&ids[i], &ids[j]),
            }
        }
        let (sources, _) = sink.finish();
        for (id, a) in sources {
            if let Some(el) = mutation
                .doc
                .get_node_mut(id)
                .and_then(|n| n.element_data_mut())
            {
                el.attrs.set(a.name, &a.value);
            }
        }
        script.map(|(i, line)| (ids[i], line))
    }
}
