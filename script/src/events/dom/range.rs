// Blink core/dom/range.cc, range_boundary_point.h and text.cc.
// A point is a UTF-16 offset in character data or a child boundary.
use super::*;
use boa_gc::{Gc, GcRefCell, WeakGc};

#[derive(Trace, Finalize, Clone, PartialEq)]
struct Point {
    container: JsObject,
    offset: usize,
}
#[derive(Trace, Finalize, JsData)]
struct Range {
    bounds: Gc<GcRefCell<[Point; 2]>>,
}
#[derive(Default)]
struct Registry(Vec<WeakGc<GcRefCell<[Point; 2]>>>);
fn registry(cx: &mut Context) -> &mut Registry {
    cx.host_defined_mut().get_mut::<Registry>().unwrap()
}
fn register(bounds: [Point; 2], cx: &mut Context) -> Range {
    let bounds = Gc::new(GcRefCell::new(bounds));
    let list = &mut registry(cx).0;
    if list.len() >= 32 && list.len() == list.capacity() {
        list.retain(WeakGc::is_upgradable)
    }
    list.push(WeakGc::new(&bounds));
    Range { bounds }
}
fn initial(doc: JsObject, cx: &mut Context) -> Range {
    let p = Point {
        container: doc,
        offset: 0,
    };
    register([p.clone(), p], cx)
}
pub(super) fn create(doc: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    Ok(Range::from_data(initial(doc.clone(), cx), cx)?.into())
}
fn visit(cx: &mut Context, mut f: impl FnMut(&mut Point)) {
    registry(cx).0.retain(|weak| {
        let Some(g) = weak.upgrade() else {
            return false;
        };
        for pt in g.borrow_mut().iter_mut() {
            f(pt)
        }
        true
    })
}
fn shift(offset: &mut usize, at: usize, removed: usize, added: usize) {
    if *offset > at {
        if *offset <= at + removed {
            *offset = at
        } else {
            *offset = *offset - removed + added
        }
    }
}
pub(super) fn child_edit(
    p: &JsObject,
    at: usize,
    removed: &[JsObject],
    added: usize,
    cx: &mut Context,
) {
    visit(cx, |point| {
        if point.container == *p {
            shift(&mut point.offset, at, removed.len(), added)
        } else if removed.iter().any(|n| contains(n, &point.container)) {
            *point = Point {
                container: p.clone(),
                offset: at,
            }
        }
    })
}
pub(super) fn text_edit(o: &JsObject, at: usize, removed: usize, added: usize, cx: &mut Context) {
    visit(cx, |point| {
        if point.container == *o {
            shift(&mut point.offset, at, removed, added)
        }
    })
}
fn length(o: &JsObject) -> usize {
    get(o, |n| {
        if matches!(n.kind, 3 | 4 | 7 | 8) {
            n.text.len()
        } else {
            n.children.len()
        }
    })
}
fn index(p: &JsObject, o: &JsObject) -> usize {
    get(p, |n| {
        n.children
            .iter()
            .position(|v| v == o)
            .expect("linked child")
    })
}
fn around(o: &JsObject, after: bool, cx: &mut Context) -> JsResult<Point> {
    let Some(p) = parent(o) else {
        return Err(event::exception("InvalidNodeTypeError", cx)?);
    };
    let offset = index(&p, o) + usize::from(after);
    Ok(Point {
        container: p,
        offset,
    })
}
fn boundary(o: JsObject, offset: usize, cx: &mut Context) -> JsResult<Point> {
    if kind(&o) == 10 {
        return Err(event::exception("InvalidNodeTypeError", cx)?);
    }
    if offset > length(&o) {
        return Err(event::exception("IndexSizeError", cx)?);
    }
    Ok(Point {
        container: o,
        offset,
    })
}
// Even positions are gaps. All boundaries inside a child sort between
// its two adjacent gaps, irrespective of that child's subtree depth.
fn path(pt: &Point) -> Vec<usize> {
    let mut result = vec![pt.offset * 2];
    let mut node = pt.container.clone();
    while let Some(p) = parent(&node) {
        result.push(index(&p, &node) * 2 + 1);
        node = p;
    }
    result.reverse();
    result
}
fn common([a, b]: &[Point; 2]) -> JsObject {
    let mut o = a.container.clone();
    while !contains(&o, &b.container) {
        let Some(p) = parent(&o) else { break };
        o = p;
    }
    o
}
fn bounds(this: &JsValue) -> JsResult<Gc<GcRefCell<[Point; 2]>>> {
    this.as_object()
        .and_then(|o| o.downcast_ref::<Range>().map(|r| r.bounds.clone()))
        .ok_or_else(|| invalid("Expected Range"))
}

pub(super) fn merge(left: &JsObject, right: &JsObject, len: usize, cx: &mut Context) {
    let Some(p) = parent(right) else { return };
    let idx = index(&p, right);
    let base = length(left) - len;
    visit(cx, |pt| {
        if pt.container == *right {
            pt.container = left.clone();
            pt.offset += base
        } else if pt.container == p && pt.offset == idx {
            pt.container = left.clone();
            pt.offset = base
        }
    })
}
pub(super) fn split(o: &JsObject, at: usize, cx: &mut Context) -> JsResult<JsObject> {
    let text = get(o, |n| n.text.iter().collect::<Vec<_>>());
    if at > text.len() {
        return Err(event::exception("IndexSizeError", cx)?);
    }
    let tail = chars(3, JsString::from(&text[at..]), owner(o), cx);
    let p = parent(o);
    if p.is_some() {
        visit(cx, |point| {
            if point.container == *o && point.offset > at {
                point.container = tail.clone();
                point.offset -= at;
            }
        });
    }
    replace_text(o, at, text.len(), JsString::default(), cx)?;
    if let Some(p) = p {
        let after = index(&p, o) + 1;
        edit::splice(
            &p,
            vec![tail.clone()],
            sibling(o, true, false),
            None,
            false,
            cx,
        )?;
        visit(cx, |pt| {
            if pt.container == p && pt.offset == after {
                pt.offset += 1
            }
        });
    }
    Ok(tail)
}

fn insert(range: &GcRefCell<[Point; 2]>, item: JsObject, cx: &mut Context) -> JsResult<()> {
    let [a, b] = range.borrow().clone();
    let o = &a.container;
    if item == *o || contains(&item, o) || matches!(kind(o), 7 | 8) || matches!(kind(&item), 9 | 10)
    {
        return Err(event::exception("HierarchyRequestError", cx)?);
    }
    let (p, before) = if matches!(kind(o), 3 | 4) {
        let Some(p) = parent(o) else {
            return Err(event::exception("HierarchyRequestError", cx)?);
        };
        (p, Some(split(o, a.offset, cx)?))
    } else {
        (o.clone(), children(o).get(a.offset).cloned())
    };
    let anchor = if before.as_ref() == Some(&item) {
        sibling(&item, true, false)
    } else {
        before
    };
    edit::splice(&p, vec![item], anchor.clone(), None, false, cx)?;
    if a == b {
        let offset = anchor.map_or_else(|| length(&p), |n| index(&p, &n));
        range.borrow_mut()[1] = Point {
            container: p,
            offset,
        };
    }
    Ok(())
}

// Build the selection before the first mutation. Partially contained
// ancestors are shallow copies, wholly contained children retain identity
// when extracted. Saving the edges also avoids reading stale offsets.
enum Part {
    Whole(JsObject, JsObject),
    Text(JsObject, JsObject, usize, usize),
}
fn process(range: &GcRefCell<[Point; 2]>, action: &str, cx: &mut Context) -> JsResult<JsObject> {
    let bounds = range.borrow().clone();
    let [a, b] = &bounds;
    let fragment = chars(11, JsString::default(), owner(&a.container), cx);
    if a == b {
        return Ok(fragment);
    }
    let copy = action == "cloneContents" || action == "toString";
    let ancestor = common(&bounds);
    let (left, right) = (path(a), path(b));
    let mut work = vec![(ancestor.clone(), fragment.clone(), true)];
    let mut parts = Vec::new();
    while let Some((o, dest, first)) = work.pop() {
        if !first {
            let before = around(&o, false, cx)?;
            let mut after = before.clone();
            after.offset += 1;
            let (l, r) = (path(&before), path(&after));
            if l >= right || r <= left {
                continue;
            }
            if l >= left && r <= right {
                if kind(&o) == 10 {
                    return Err(event::exception("HierarchyRequestError", cx)?);
                }
                parts.push(Part::Whole(o, dest));
                continue;
            }
        }
        if matches!(kind(&o), 3 | 4 | 7 | 8) {
            let start = if o == a.container { a.offset } else { 0 };
            let end = if o == b.container {
                b.offset
            } else {
                length(&o)
            };
            parts.push(Part::Text(o, dest, start, end));
        } else {
            let child_dest = if first {
                dest
            } else {
                let clone = shallow(&o, cx);
                parts.push(Part::Whole(clone.clone(), dest));
                clone
            };
            for child in children(&o).into_iter().rev() {
                work.push((child, child_dest.clone(), false))
            }
        }
    }
    let collapse = if contains(&a.container, &b.container) {
        a.clone()
    } else {
        let mut partial = a.container.clone();
        while let Some(p) = parent(&partial) {
            if p == ancestor {
                break;
            }
            partial = p;
        }
        around(&partial, true, cx)?
    };
    for part in parts {
        match part {
            Part::Whole(o, dest) => {
                let item = if copy && parent(&o).is_some() {
                    node(&copy_node(&o, true, cx)?)?
                } else {
                    if !copy {
                        edit::mutate("remove", &o, &[], cx)?;
                    }
                    o
                };
                if action != "deleteContents" {
                    edit::link(&dest, &item)
                }
            }
            Part::Text(o, dest, start, end) => {
                if action != "deleteContents" {
                    let item = shallow(&o, cx);
                    let data = get(&o, |n| {
                        n.text
                            .iter()
                            .skip(start)
                            .take(end.saturating_sub(start))
                            .collect::<Vec<_>>()
                    });
                    update(&item, |n| n.text = JsString::from(data.as_slice()));
                    edit::link(&dest, &item)
                }
                if !copy {
                    replace_text(&o, start, end, JsString::default(), cx)?
                }
            }
        }
    }
    if !copy {
        *range.borrow_mut() = [collapse.clone(), collapse]
    }
    Ok(fragment)
}

fn select(o: &JsObject, contents: bool, cx: &mut Context) -> JsResult<[Point; 2]> {
    if contents {
        Ok([
            boundary(o.clone(), 0, cx)?,
            boundary(o.clone(), length(o), cx)?,
        ])
    } else {
        Ok([around(o, false, cx)?, around(o, true, cx)?])
    }
}
// Range::GetBorderAndTextQuads visits fully selected outer elements
// and selected text runs in DOM order. Locate each text in the projected
// child list, including manual distribution and fallback suppression.
pub(super) struct GeometryPart(pub JsObject, pub Option<[usize; 3]>);
fn text_position(o: &JsObject) -> Option<(JsObject, usize)> {
    let p = parent(o)?;
    if let Some(host) = shadow::host(&p) {
        return Some((host, index(&p, o)));
    }
    if get(&p, |n| n.attached.is_some()) {
        let slot = slots::assigned_slot(o, false)?;
        let i = slots::assigned(&slot).iter().position(|v| v == o)?;
        return Some((slot, i));
    }
    if kind(&p) != 1 || (select::tag(&p, "SLOT") && !slots::assigned(&p).is_empty()) {
        return None;
    }
    Some((p.clone(), index(&p, o)))
}
fn geometry_parts(pair: &[Point; 2]) -> JsResult<Vec<GeometryPart>> {
    let [a, b] = pair;
    let mut parts = vec![];
    let start = path(a);
    let end = path(b);
    let top = common(pair);
    let mut prefix = path(&Point {
        container: top.clone(),
        offset: 0,
    });
    prefix.pop();
    let mut pending = vec![(top, prefix, false)];
    while let Some((o, prefix, inside)) = pending.pop() {
        if parts.len() >= 16384 || prefix.len() > 512 {
            return Err(invalid("Range too large"));
        }
        if matches!(kind(&o), 3 | 4) {
            let from = if a.container == o { a.offset } else { 0 };
            let to = if b.container == o {
                b.offset
            } else {
                length(&o)
            };
            if let Some((p, i)) = text_position(&o) {
                parts.push(GeometryPart(p, Some([i, from, to])));
            }
            continue;
        }
        let selected = inside || (!start.starts_with(&prefix) && !end.starts_with(&prefix));
        if !inside && selected && kind(&o) == 1 {
            parts.push(GeometryPart(o.clone(), None));
        }
        let depth = prefix.len();
        for (i, child) in children(&o).into_iter().enumerate().rev() {
            let coord = i * 2 + 1;
            if (start.starts_with(&prefix) && coord < start[depth])
                || (end.starts_with(&prefix) && coord > end[depth])
            {
                continue;
            }
            let mut next = prefix.clone();
            next.push(coord);
            pending.push((child, next, selected));
        }
    }
    Ok(parts)
}

fn invoke(name: &str, this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let r = bounds(this)?;
    match name {
        "getBoundingClientRect" | "getClientRects" => {
            let pair = r.borrow().clone();
            let parts = geometry_parts(&pair)?;
            let result = if parts.is_empty() {
                serde_json::Value::Null
            } else {
                fonts::measure(Some(&pair[0].container), Some(&parts), cx)?
            };
            return geometry::answer(name, &result, None, cx);
        }
        "setStart" | "setEnd" | "setStartBefore" | "setEndBefore" | "setStartAfter"
        | "setEndAfter" => {
            let o = node(required(args, 0)?)?;
            let pt = if name.ends_with("Before") || name.ends_with("After") {
                around(&o, name.ends_with("After"), cx)?
            } else {
                let offset = required(args, 1)?.to_u32(cx)? as usize;
                boundary(o, offset, cx)?
            };
            let mut pair = r.borrow_mut();
            let i = usize::from(name.starts_with("setEnd"));
            pair[i] = pt.clone();
            if root(&pair[0].container) != root(&pair[1].container)
                || path(&pair[0]) > path(&pair[1])
            {
                pair[1 - i] = pt
            }
        }
        "collapse" => {
            let i = usize::from(!args.get_or_undefined(0).to_boolean());
            let mut pair = r.borrow_mut();
            pair[1 - i] = pair[i].clone();
        }
        "selectNode" | "selectNodeContents" => {
            *r.borrow_mut() = select(&node(required(args, 0)?)?, name == "selectNodeContents", cx)?
        }
        "cloneRange" => return Ok(Range::from_data(register(r.borrow().clone(), cx), cx)?.into()),
        "insertNode" => insert(&r, node(required(args, 0)?)?, cx)?,
        "surroundContents" => {
            let wrapper = node(required(args, 0)?)?;
            let [a, b] = r.borrow().clone();
            let container = |o: &JsObject| {
                if matches!(kind(o), 3 | 4) {
                    parent(o)
                } else {
                    Some(o.clone())
                }
            };
            if container(&a.container) != container(&b.container) {
                return Err(event::exception("InvalidStateError", cx)?);
            }
            if kind(&wrapper) != 1 {
                return Err(event::exception("InvalidNodeTypeError", cx)?);
            }
            let frag = process(&r, "extractContents", cx)?;
            edit::replace_all(&wrapper, vec![], cx)?;
            insert(&r, wrapper.clone(), cx)?;
            edit::splice(&wrapper, vec![frag], None, None, false, cx)?;
            *r.borrow_mut() = select(&wrapper, false, cx)?;
        }
        "extractContents" | "cloneContents" => return Ok(process(&r, name, cx)?.into()),
        "deleteContents" => {
            process(&r, name, cx)?;
        }
        "toString" => return read(&process(&r, name, cx)?, "textContent", cx),
        _ => (),
    }
    Ok(JsValue::undefined())
}
impl Class for Range {
    const NAME: &'static str = "Range";
    fn data_constructor(_: &JsValue, _: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let doc = node(&cx.global_object().get(js_string!("document"), cx)?)?;
        Ok(initial(doc, cx))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        for (name, len) in [
            ("getBoundingClientRect", 0),
            ("getClientRects", 0),
            ("setStart", 2),
            ("setEnd", 2),
            ("setStartBefore", 1),
            ("setEndBefore", 1),
            ("setStartAfter", 1),
            ("setEndAfter", 1),
            ("collapse", 0),
            ("selectNode", 1),
            ("selectNodeContents", 1),
            ("cloneRange", 0),
            ("insertNode", 1),
            ("surroundContents", 1),
            ("extractContents", 0),
            ("deleteContents", 0),
            ("cloneContents", 0),
            ("toString", 0),
            ("detach", 0),
        ] {
            class.method(
                JsString::from(name),
                len,
                NativeFunction::from_copy_closure(move |t, args, cx| invoke(name, t, args, cx)),
            );
        }
        for name in [
            "startContainer",
            "endContainer",
            "startOffset",
            "endOffset",
            "collapsed",
            "commonAncestorContainer",
        ] {
            let getter = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |t, _, _| {
                    let pair = bounds(t)?;
                    let data = pair.borrow();
                    let pt = &data[usize::from(name.starts_with("end"))];
                    Ok(match name {
                        "collapsed" => (data[0] == data[1]).into(),
                        "commonAncestorContainer" => common(&data).into(),
                        _ if name.ends_with("Offset") => pt.offset.into(),
                        _ => pt.container.clone().into(),
                    })
                }),
            )
            .build();
            class.accessor(JsString::from(name), Some(getter), None, ACCESS);
        }
        Ok(())
    }
}
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.insert_data(Registry::default());
    cx.register_global_class::<Range>()
}
