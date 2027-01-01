// Blink ModuleTreeLinker::FindFirstParseError and V8 SourceTextModule's
// FinishInstantiate / ResolveExport. See upstream/NOTICES and V8-LICENSE.
use super::{Fault, Kind, Map, failure};
use boa_ast::{
    ModuleItem, Statement, StatementListItem,
    declaration::{
        ExportDeclaration, ExportEntry, ImportAttribute, ImportName, ReExportImportName,
    },
    scope::Scope,
};
use boa_engine::{Context, JsNativeError, JsResult, Module, Source};
use boa_interner::{Interner, Sym};
use boa_parser::Parser;
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    path::Path,
    rc::Rc,
};

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct Request(Sym, Kind);

impl Request {
    fn new(spec: Sym, attrs: &[ImportAttribute], names: &Interner) -> JsResult<Self> {
        let kind = match attrs {
            [] => Kind::JavaScript,
            [a] if names.resolve_expect(a.key()).utf8() == Some("type")
                && names.resolve_expect(a.value()).utf8() == Some("json") =>
            {
                Kind::Json
            }
            _ => return Err(failure()),
        };
        Ok(Self(spec, kind))
    }
}

#[derive(Clone, Copy)]
enum Binding {
    Local(Sym),
    Indirect(Request, Sym),
    Namespace(Request),
}

#[derive(Default)]
struct Entries {
    requests: Vec<Request>,
    imports: Vec<(Request, Sym)>,
    exports: HashMap<Sym, Binding>,
    indirect: Vec<Sym>,
    stars: Vec<Request>,
}

impl Entries {
    fn read(ast: &boa_ast::Module, base: &str, map: &Map, names: &Interner) -> JsResult<Self> {
        let mut entries = Self::default();
        let mut seen = HashSet::new();
        for item in ast.items().items() {
            let request = match item {
                ModuleItem::ImportDeclaration(i) => {
                    Request::new(i.specifier().sym(), i.attributes(), names)?
                }
                ModuleItem::ExportDeclaration(e) => {
                    let ExportDeclaration::ReExport {
                        specifier,
                        attributes,
                        ..
                    } = &**e
                    else {
                        continue;
                    };
                    Request::new(specifier.sym(), attributes, names)?
                }
                _ => continue,
            };
            if seen.insert(request) {
                // Invalid specifiers make the entire record a parse error.
                map.resolve(
                    &String::from_utf16_lossy(names.resolve_expect(request.0).utf16()),
                    base,
                )?;
                entries.requests.push(request);
            }
        }
        let mut imported = HashMap::new();
        for entry in ast.items().import_entries() {
            let request = Request::new(entry.module_request(), entry.attributes(), names)?;
            let binding = match entry.import_name() {
                ImportName::Namespace => Binding::Namespace(request),
                ImportName::Name(name) => {
                    entries.imports.push((request, name));
                    Binding::Indirect(request, name)
                }
            };
            imported.insert(entry.local_name().sym(), binding);
        }
        for entry in ast.items().export_entries() {
            let (name, binding) = match entry {
                ExportEntry::StarReExport {
                    module_request,
                    attributes,
                } => {
                    entries
                        .stars
                        .push(Request::new(module_request, &attributes, names)?);
                    continue;
                }
                ExportEntry::Ordinary(e) => (
                    e.export_name(),
                    imported
                        .get(&e.local_name())
                        .copied()
                        .unwrap_or(Binding::Local(e.local_name())),
                ),
                ExportEntry::ReExport(e) => {
                    let request = Request::new(e.module_request(), e.attributes(), names)?;
                    let value = match e.import_name() {
                        ReExportImportName::Name(name) => Binding::Indirect(request, name),
                        ReExportImportName::Star => Binding::Namespace(request),
                    };
                    (e.export_name(), value)
                }
            };
            if matches!(binding, Binding::Indirect(..)) {
                entries.indirect.push(name);
            }
            entries.exports.insert(name, binding);
        }
        Ok(entries)
    }
}

pub(super) struct Record {
    pub(super) module: Module,
    entries: Entries,
    prepared: Cell<bool>,
}

impl Record {
    pub fn parse(text: &str, url: &str, map: &Map, cx: &mut Context) -> JsResult<Rc<Self>> {
        // Boa keeps the request table private. Use a temporary scope for
        // the metadata pass and retain only interned names and source order.
        let parse = |text: &str, names: &mut Interner| {
            Parser::new(Source::from_bytes(text)).parse_module(&Scope::new_global(), names)
        };
        let terminated;
        let (text, ast) = match parse(text, cx.interner_mut()) {
            Ok(ast) => (text, ast),
            Err(e @ boa_parser::Error::AbruptEnd) => {
                // Boa 0.22 peeks for "from" after a named export list even
                // at EOF. Apply ASI only if the repaired AST ends in exactly
                // that declaration, never for an incomplete statement.
                terminated = format!("{text}\n;");
                let Ok(ast) = parse(&terminated, cx.interner_mut()) else {
                    return Err(e.into());
                };
                // The line break terminates the export and leaves the
                // inserted semicolon as a separate empty statement.
                let mut items = ast.items().items().iter().rev();
                if matches!(items.clone().next(),
                    Some(ModuleItem::StatementListItem(StatementListItem::Statement(s)))
                    if matches!(**s, Statement::Empty))
                {
                    items.next();
                }
                if !matches!(items.next(), Some(ModuleItem::ExportDeclaration(d))
                    if matches!(**d, ExportDeclaration::List(_)))
                {
                    return Err(e.into());
                }
                (terminated.as_str(), ast)
            }
            Err(e) => return Err(e.into()),
        };
        let entries = Entries::read(&ast, url, map, cx.interner())?;
        drop(ast);
        let module = Module::parse(Source::from_bytes(text).with_path(Path::new(url)), None, cx)?;
        Ok(Rc::new(Self {
            module,
            entries,
            prepared: Cell::new(false),
        }))
    }

    pub fn json(module: Module) -> Rc<Self> {
        let mut entries = Entries::default();
        entries
            .exports
            .insert(Sym::DEFAULT, Binding::Local(Sym::DEFAULT));
        Rc::new(Self {
            module,
            entries,
            prepared: Cell::new(true),
        })
    }

    fn file(&self) -> &str {
        self.module
            .path()
            .and_then(Path::to_str)
            .unwrap_or_default()
    }

    pub fn prepare(self: Rc<Self>, map: &Map, cx: &mut Context) -> Result<Module, Fault> {
        if !self.prepared.get() {
            let mut graph = Graph::default();
            graph.visit(self.clone(), map, cx)?;
            if let Some(error) = graph.first_parse_error {
                return Err(error);
            }
            graph.check_bindings(cx.interner())?;
            for node in graph.nodes {
                node.record.prepared.set(true);
            }
        }
        Ok(self.module.clone())
    }
}

struct Node {
    record: Rc<Record>,
    targets: HashMap<Request, usize>,
}

#[derive(Default)]
struct Graph {
    nodes: Vec<Node>,
    postorder: Vec<usize>,
    first_parse_error: Option<Fault>,
}

impl Graph {
    // The module map is shared across roots, the discovered set is not.
    // Insert before descent. A later fetch failure takes precedence over
    // an earlier parse error, so keep visiting after a cached syntax error.
    fn visit(&mut self, record: Rc<Record>, map: &Map, cx: &mut Context) -> Result<usize, Fault> {
        if let Some(index) = self
            .nodes
            .iter()
            .position(|n| Rc::ptr_eq(&record, &n.record))
        {
            return Ok(index);
        }
        let index = self.nodes.len();
        self.nodes.push(Node {
            record: record.clone(),
            targets: HashMap::new(),
        });
        let options = map.options_for(&record.module);
        for &request in &record.entries.requests {
            let spec = String::from_utf16_lossy(cx.interner().resolve_expect(request.0).utf16());
            let url = map
                .resolve(&spec, record.file())
                .map_err(|error| Fault::Script {
                    file: record.file().into(),
                    error,
                })?;
            match map.fetch(url, request.1, None, &options, cx) {
                Ok(child) => {
                    let target = self.visit(child, map, cx)?;
                    self.nodes[index].targets.insert(request, target);
                }
                Err(Fault::Fetch) => return Err(Fault::Fetch),
                Err(fault @ Fault::Script { .. }) => {
                    self.first_parse_error.get_or_insert(fault);
                }
            }
        }
        self.postorder.push(index);
        Ok(index)
    }
}

// Compare the identity of the final binding, not the path taken to it.
// Namespace objects have no local binding name.
type Slot = (usize, Option<Sym>);

struct Lookup<'a> {
    graph: &'a Graph,
    names: &'a Interner,
    seen: HashSet<(usize, Sym)>,
}

impl Graph {
    fn check_bindings(&self, names: &Interner) -> Result<(), Fault> {
        let mut lookup = Lookup {
            graph: self,
            names,
            seen: HashSet::new(),
        };
        for &index in &self.postorder {
            let node = &self.nodes[index];
            for &(request, name) in &node.record.entries.imports {
                lookup.seen.clear();
                lookup.find(index, request, name)?;
            }
            for &name in &node.record.entries.indirect {
                // V8 begins at the re-exporting module itself. This matters
                // when the last edge of a cycle points back to this export.
                if let Binding::Indirect(request, imported) = node.record.entries.exports[&name] {
                    lookup.seen.clear();
                    lookup.seen.insert((index, name));
                    lookup.find(index, request, imported)?;
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Edge {
    from: usize,
    request: Request,
    name: Sym,
}

struct Stars {
    edge: Edge,
    next: usize,
    found: Option<Slot>,
}

enum Problem {
    Cycle,
    Ambiguous,
    Missing,
}

impl Lookup<'_> {
    fn syntax(&self, edge: Edge, message: Problem) -> Fault {
        let spec = self.names.resolve_expect(edge.request.0);
        let label = self.names.resolve_expect(edge.name);
        let text = match message {
            Problem::Cycle => format!("Detected cycle while resolving name '{label}' in '{spec}'"),
            Problem::Ambiguous => format!(
                "The requested module '{spec}' contains conflicting star exports for name '{label}'"
            ),
            Problem::Missing => {
                format!("The requested module '{spec}' does not provide an export named '{label}'")
            }
        };
        Fault::Script {
            file: self.graph.nodes[edge.from].record.file().into(),
            error: JsNativeError::syntax().with_message(text).into(),
        }
    }

    fn target(&self, edge: Edge) -> usize {
        self.graph.nodes[edge.from].targets[&edge.request]
    }

    fn find(&mut self, from: usize, request: Request, name: Sym) -> Result<(), Fault> {
        // Alias chains and nested stars can be much deeper than the number
        // of distinct URLs. Keep the traversal off the Rust call stack.
        let mut stack = Vec::<Stars>::new();
        let mut edge = Edge {
            from,
            request,
            name,
        };
        'descend: loop {
            let index = self.target(edge);
            let node = &self.graph.nodes[index];
            let entries = &node.record.entries;
            let mut result = match entries.exports.get(&edge.name) {
                Some(Binding::Local(local)) => Some((index, Some(*local))),
                Some(Binding::Namespace(req)) => Some((node.targets[req], None)),
                _ if !self.seen.insert((index, edge.name)) => {
                    if stack.is_empty() {
                        return Err(self.syntax(edge, Problem::Cycle));
                    }
                    None
                }
                Some(&Binding::Indirect(request, name)) => {
                    edge = Edge {
                        from: index,
                        request,
                        name,
                    };
                    continue;
                }
                None => {
                    if edge.name != Sym::DEFAULT
                        && let Some(&request) = entries.stars.first()
                    {
                        stack.push(Stars {
                            edge,
                            next: 1,
                            found: None,
                        });
                        edge = Edge {
                            from: index,
                            request,
                            name: edge.name,
                        };
                        continue;
                    }
                    None
                }
            };
            while let Some(mut branch) = stack.pop() {
                if let Some(slot) = result {
                    if branch.found.is_some_and(|previous| previous != slot) {
                        return Err(self.syntax(branch.edge, Problem::Ambiguous));
                    }
                    branch.found = Some(slot);
                }
                edge = branch.edge;
                let from = self.target(edge);
                if let Some(&request) = self.graph.nodes[from].record.entries.stars.get(branch.next)
                {
                    branch.next += 1;
                    stack.push(branch);
                    edge = Edge {
                        from,
                        request,
                        name: edge.name,
                    };
                    continue 'descend;
                }
                result = branch.found;
            }
            return result
                .map(|_| ())
                .ok_or_else(|| self.syntax(edge, Problem::Missing));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_semicolon_at_end_of_export_list() {
        let mut cx = Context::default();
        let map = Map::default();
        for text in [
            "const n=1; export {n}",
            "export {} // end",
            "export {} /* end */",
        ] {
            assert!(
                Record::parse(text, "https://example.test/a", &map, &mut cx).is_ok(),
                "{text}"
            );
        }
        for text in [
            "if(true)",
            "export {} from",
            "const n=",
            "export {missing}",
            "export {}\nwhile(false)",
        ] {
            assert!(
                Record::parse(text, "https://example.test/b", &map, &mut cx).is_err(),
                "{text}"
            );
        }
    }

    #[test]
    #[ignore = "Run upstream/compare-modules.sh against pinned Blink sources"]
    fn compare_first_parse_error() {
        use url::Url;
        let mut cx = Context::default();
        let path = std::env::var("BLINK_MODULE_VECTORS").unwrap();
        let data = std::fs::read_to_string(path).unwrap();
        let url = |id| Url::parse(&format!("https://example.test/{id}")).unwrap();
        let mut counts = [0usize; 3];
        for line in data.lines() {
            let v: Vec<i32> = line
                .split_whitespace()
                .map(|s| s.parse().unwrap())
                .collect();
            assert_eq!(v.len(), 12);
            let map = Map::default();
            *map.document.borrow_mut() = Some(url(0));
            for id in 0..6 {
                let src = if id < 4 {
                    let n = 2 * id as usize;
                    format!("import './{}'; import './{}';", v[n], v[n + 1])
                } else {
                    "export let = 1".into()
                };
                map.entries.borrow_mut().insert(
                    (url(id), Kind::JavaScript),
                    (
                        url(id).to_string(),
                        Record::parse(&src, url(id).as_str(), &map, &mut cx),
                    ),
                );
            }
            for (root, expected) in v[8..].iter().copied().enumerate() {
                let module = map
                    .fetch(
                        url(root as i32),
                        Kind::JavaScript,
                        None,
                        &Default::default(),
                        &mut cx,
                    )
                    .unwrap();
                let error = module.prepare(&map, &mut cx).err().map(|e| match e {
                    Fault::Fetch => panic!("all modules should be cached"),
                    Fault::Script { file, .. } => file,
                });
                assert_eq!(
                    error,
                    (expected >= 0).then(|| url(expected).to_string()),
                    "root {root}, {line}"
                );
                counts[match expected {
                    -1 => 0,
                    4 => 1,
                    5 => 2,
                    _ => unreachable!(),
                }] += 1;
            }
        }
        assert_eq!(counts.iter().sum::<usize>(), 2048);
        assert!(counts.iter().all(|&n| n > 0));
        println!("Blink matched 2048 module roots (success, error A, error B: {counts:?})");
    }
}
