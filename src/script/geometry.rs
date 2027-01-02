// Blink Element::GetBoundingClientRect / getClientRects and CSSOM View.
// The worker refers only to its own element slots. Never send renderer IDs
// or use the geometry of detached boxes left behind by an earlier layout.
use super::*;
use style::properties::generated::longhands::position::computed_value::T as Position;

use blitz_dom::BaseDocument;
use kurbo::{Affine, Rect};
use parley::{Affinity, Cursor, Selection};
const LIMIT: usize = 16384;

// Paint stores local transformations in device pixels. Each transformation
// acts about its own border-box origin. Compose before finding axis-aligned
// bounds, so e.g. two opposite rotations cancel without inflating the box.
fn transform(doc: &BaseDocument, id: NodeId) -> Affine {
    let scale = f64::from(doc.viewport().scale());
    let mut t = Affine::IDENTITY;
    let mut current = doc.get_node(id);
    while let Some(n) = current {
        if let Some(a) = n.transform().as_deref()
            && let Some(r) = doc.get_client_bounding_rect(n.id)
        {
            let [xx, yx, xy, yy, x, y] = a.as_coeffs();
            t = Affine::translate((r.x, r.y))
                * Affine::new([xx, yx, xy, yy, x / scale, y / scale])
                * Affine::translate((-r.x, -r.y))
                * t;
        }
        current = n.parent_node();
    }
    t
}

fn visible(doc: &BaseDocument, id: NodeId) -> bool {
    let Some(mut current) = doc.get_node(id) else {
        return false;
    };
    while current.id != doc.root_node().id {
        if current.display_style().is_none_or(|d| d.is_none()) {
            return false;
        }
        let Some(p) = current.parent_node() else {
            return false;
        };
        current = p;
    }
    true
}
// Empty non-atomic inlines have no glyph fragments. Anchor the zero-width
// box at the adjacent text/inline-box boundary. A phantom line has no height.
fn empty_inline(doc: &BaseDocument, id: NodeId) -> Option<Rect> {
    let n = doc.get_node(id)?;
    if !n.children.is_empty() || !n.is_non_atomic_inline() {
        return None;
    }
    let root = n.inline_root_ancestor()?;
    let inline = root.element_data()?.inline_layout_data.as_deref()?;
    let origin = doc.get_client_bounding_rect(root.id)?;
    let l = root.unrounded_layout();
    let x = origin.x + f64::from(l.padding.left + l.border.left) - root.scroll_offset().x;
    let y = origin.y + f64::from(l.padding.top + l.border.top + inline.block_offset)
        - root.scroll_offset().y;
    if inline.text.is_empty() {
        return Some(Rect::new(x, y, x, y));
    }
    let layout = &inline.layout;
    let map = &inline.offset_map;
    let offset = n
        .parent_node()?
        .children
        .iter()
        .take_while(|&&c| c != id)
        .filter_map(|c| map.layout_range(c.as_u64()))
        .last()
        .map_or(0, |r| r.end);
    let cursor = Cursor::from_byte_index(layout, offset, Affinity::Downstream);
    let caret = cursor.geometry(layout, 0.);
    let scale = f64::from(layout.scale());
    let line = layout.lines().find(|l| l.text_range().end >= offset)?;
    let metrics = line.metrics();
    let left = x + caret.x0 / scale;
    let (top, bottom) = if let Some(run) = line.runs().next() {
        let font = run.font_metrics();
        (
            metrics.baseline - font.ascent.round(),
            metrics.baseline + font.descent.round(),
        )
    } else {
        (metrics.block_min_coord, metrics.block_max_coord)
    };
    Some(Rect::new(
        left,
        y + f64::from(top) / scale,
        left,
        y + f64::from(bottom) / scale,
    ))
}

fn offset_parent(doc: &BaseDocument, id: NodeId) -> Option<NodeId> {
    use style::values::computed::Contain;
    let node = doc.get_node(id)?;
    let fixed = node.position() == Position::Fixed;
    let mut current = node.parent_node();
    while let Some(p) = current {
        current = p.parent_node();
        let Some(el) = p.element_data() else { continue };
        let Some(style) = p.primary_styles() else {
            continue;
        };
        let b = style.get_box();
        if !p.has_boxes() {
            continue;
        }
        if b.has_transform_or_perspective()
            || !style.get_effects().filter.0.is_empty()
            || b.slow_clone_contain()
                .intersects(Contain::PAINT | Contain::LAYOUT)
        {
            return Some(p.id);
        }
        let name: &str = el.name.local.as_ref();
        if !fixed
            && (p.position() != Position::Static
                || name == "body"
                || (node.position() == Position::Static && matches!(name, "table" | "td" | "th")))
        {
            return Some(p.id);
        }
    }
    None
}

fn fragments(doc: &BaseDocument, id: NodeId, out: &mut Vec<Rect>) {
    if !doc.get_node(id).is_some_and(|n| n.has_boxes()) || !visible(doc, id) {
        return;
    }
    let t = transform(doc, id);
    let list = doc.node_client_rects(id);
    if list.is_empty()
        && let Some(r) = empty_inline(doc, id)
    {
        out.push(t.transform_rect_bbox(r));
    }
    for r in list.iter().take(LIMIT - out.len()) {
        out.push(t.transform_rect_bbox(Rect::new(r.x, r.y, r.x + r.width, r.y + r.height)));
    }
}
fn encode(rects: &[Rect]) -> Value {
    let coords = |r: &Rect| [r.x0, r.y0, r.width(), r.height()];
    let bounds = rects
        .iter()
        .copied()
        .filter(|r| r.width() > 0. && r.height() > 0.)
        .reduce(|a, b| a.union(b))
        .or_else(|| rects.first().copied())
        .unwrap_or_default();
    json!({"bounds":coords(&bounds),"rects":rects.iter().map(coords).collect::<Vec<_>>()})
}

// TextOffsetMap maps the source node's UTF-8 byte boundaries through
// whitespace collapsing and text transforms into shaped layout text.
fn text(
    doc: &BaseDocument,
    parent: NodeId,
    [index, start, end]: [usize; 3],
    out: &mut Vec<Rect>,
) -> Option<()> {
    let p = doc.get_node(parent)?;
    let child = doc.get_node(*p.children.get(index)?)?;
    let blitz_dom::NodeData::Text(data) = &child.data else {
        return None;
    };
    let root = child
        .inline_root_ancestor()
        .or_else(|| p.inline_root_ancestor())?;
    let inline = root.element_data()?.inline_layout_data.as_deref()?;
    let layout = &inline.layout;
    let offset = |units: usize, round_up: bool| -> Option<usize> {
        let mut pos = 0;
        let mut byte = 0;
        for c in data.content.chars() {
            if pos >= units {
                break;
            }
            pos += c.len_utf16();
            if pos > units && !round_up {
                break;
            }
            byte += c.len_utf8();
        }
        if pos < units {
            return None;
        }
        inline.offset_map.layout_offset(child.id.as_u64(), byte)
    };
    let from = offset(start, false)?;
    let to = offset(end, start != end)?;
    if from > to || to > inline.text.len() || layout.is_empty() {
        return None;
    }
    let origin = doc.get_client_bounding_rect(root.id)?;
    let l = root.unrounded_layout();
    let base = Affine::translate((
        origin.x + f64::from(l.border.left + l.padding.left) - root.scroll_offset().x,
        origin.y + f64::from(l.border.top + l.padding.top + inline.block_offset)
            - root.scroll_offset().y,
    ));
    let t = transform(doc, parent) * base * Affine::scale(1. / f64::from(layout.scale()));
    let a = Cursor::from_byte_index(layout, from, Affinity::Downstream);
    if from == to {
        let r = a.geometry(layout, 0.);
        out.push(t.transform_rect_bbox(Rect::new(r.x0, r.y0, r.x1, r.y1)));
    } else {
        let b = Cursor::from_byte_index(layout, to, Affinity::Downstream);
        Selection::new(a, b).geometry_with(layout, |r, _| {
            if out.len() < LIMIT {
                out.push(t.transform_rect_bbox(Rect::new(r.x0, r.y0, r.x1, r.y1)));
            }
        });
    }
    Some(())
}

pub(super) fn range(page: &Page, ids: &[NodeId], items: &Value) -> Result<Value> {
    let items = items
        .as_array()
        .filter(|a| a.len() <= LIMIT)
        .ok_or("invalid range size")?;
    let mut rects = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for part in items {
        if rects.len() >= LIMIT {
            break;
        }
        let fields = part.as_array().ok_or("invalid range part")?;
        let num = |i: usize| {
            part[i]
                .as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .ok_or("invalid range index")
        };
        let id = *ids.get(num(0)?).ok_or("unknown range element")?;
        match fields.len() {
            1 if seen.insert((id, None)) => fragments(&page.doc, id, &mut rects),
            4 if seen.insert((id, Some(num(1)?))) => {
                if visible(&page.doc, id) {
                    text(&page.doc, id, [num(1)?, num(2)?, num(3)?], &mut rects);
                }
            }
            _ => return Err("invalid range part".into()),
        }
    }
    Ok(encode(&rects))
}

pub(super) fn measure(page: &Page, ids: &[NodeId], id: NodeId) -> Value {
    let doc = &page.doc;
    let Some(node) = doc.get_node(id) else {
        return Value::Null;
    };
    let root = doc.try_root_element().is_some_and(|n| n.id == id);
    let body = node
        .element_data()
        .is_some_and(|el| el.name.local == html5ever::local_name!("body"));
    let viewport = if page.queue.quirks { body } else { root };
    let (vw, vh) = doc.viewport().logical_size();
    let mut result = if viewport {
        json!({"clientWidth":vw.round(),"clientHeight":vh.round()})
    } else {
        json!({})
    };
    let effects = doc.css_effects(id);
    if !effects.is_empty() {
        result["effects"] = json!(effects);
        result["timelineMs"] = json!((doc.frame_time() - doc.time_origin()).as_secs_f64() * 1000.);
    }
    if !node.has_boxes() || !visible(doc, id) {
        return result;
    }
    let mut rects = vec![];
    fragments(doc, id, &mut rects);
    result
        .as_object_mut()
        .unwrap()
        .append(encode(&rects).as_object_mut().unwrap());
    let parent = if root || body {
        None
    } else {
        offset_parent(doc, id)
    };
    if let Some(r) = doc.offset_rect(id) {
        result["offsetLeft"] = json!(if body { 0. } else { r.x.round() });
        result["offsetTop"] = json!(if body { 0. } else { r.y.round() });
        result["offsetWidth"] = json!(r.width.round());
        result["offsetHeight"] = json!(r.height.round());
    } else if let Some(r) = empty_inline(doc, id) {
        let mut x = r.x0;
        let mut y = r.y0;
        if let Some(p) = parent.and_then(|i| doc.get_node(i))
            && (p.position() != Position::Static
                || !p
                    .data
                    .is_element_with_tag_name(&html5ever::local_name!("body")))
            && let Some(b) = doc.get_client_bounding_rect(p.id)
        {
            x -= b.x + f64::from(p.unrounded_layout().border.left);
            y -= b.y + f64::from(p.unrounded_layout().border.top);
        }
        result["offsetLeft"] = json!(x.round());
        result["offsetTop"] = json!(y.round());
        result["offsetHeight"] = json!(r.height().round());
    }
    if let Some(parent) = parent
        && let Some(slot) = ids.iter().position(|&v| v == parent)
    {
        result["offsetParent"] = json!(slot);
    }
    if !node.is_non_atomic_inline() {
        if !viewport {
            let border = node.final_layout().border;
            result["clientLeft"] = json!(border.left.round());
            result["clientTop"] = json!(border.top.round());
            result["clientWidth"] = json!(node.client_width().max(0.).round());
            result["clientHeight"] = json!(node.client_height().max(0.).round());
        }
        result["scrollWidth"] = json!(
            node.scroll_width()
                .max(if viewport { vw } else { 0. })
                .round()
        );
        result["scrollHeight"] = json!(
            node.scroll_height()
                .max(if viewport { vh } else { 0. })
                .round()
        );
    }
    result
}
