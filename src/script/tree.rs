// Treat every worker response as untrusted. Validate the whole graph before
// touching the renderer, including detached components kept for later reuse.
use super::*;
use html5ever::{QualName, ns};
use std::collections::HashSet;
use style_dom::ElementState;

use base64::prelude::{BASE64_STANDARD, Engine as _};
use blitz_dom::node::{ImageData, RasterImageData, SpecialElementData};

fn canvas_frame(frame: &Value, remaining: &mut usize) -> Result<SpecialElementData> {
    if frame.is_null() {
        return Ok(SpecialElementData::None);
    }
    let size = |v: &Value| {
        v.as_u64()
            .filter(|n| (1..=8192).contains(n))
            .ok_or("invalid canvas dimension")
    };
    let w = size(&frame[0])?;
    let h = size(&frame[1])?;
    let len = (w * h * 4) as usize;
    *remaining = remaining.checked_sub(len).ok_or("canvas frame too large")?;
    let encoded = frame[2].as_str().ok_or("missing pixels")?;
    if encoded.len() != len.div_ceil(3) * 4 {
        return Err("invalid frame length".into());
    }
    let rgba = BASE64_STANDARD.decode(encoded)?;
    if rgba.len() != len {
        return Err("invalid pixel count".into());
    }
    Ok(SpecialElementData::Image(Box::new(ImageData::Raster(
        RasterImageData::new(w as u32, h as u32, std::sync::Arc::new(rgba)),
    ))))
}

// Wire order mirrors dom::validity::style_state. Never import arbitrary
// ElementState bits from a worker.
const FORM_FLAGS: [ElementState; 8] = [
    ElementState::VALID,
    ElementState::INVALID,
    ElementState::DISABLED,
    ElementState::ENABLED,
    ElementState::REQUIRED,
    ElementState::OPTIONAL_,
    ElementState::CHECKED,
    ElementState::INDETERMINATE,
];

fn validate(old: &Value, rows: &[Value]) -> Result<()> {
    if rows.len() < old.as_array().ok_or("missing prior tree")?.len() || rows.len() > 16384 {
        return Err("invalid element count".into());
    }
    let mut parents = vec![None; rows.len()];
    for (i, row) in rows.iter().enumerate() {
        let tag = row["tagName"].as_str().ok_or("missing tag")?;
        if tag.is_empty() || (!old[i].is_null() && old[i]["tagName"] != tag) {
            return Err("unexpected tag".into());
        }
        if row.get("namespaceURI").is_some_and(|ns| !ns.is_string())
            || (!old[i].is_null() && row["namespaceURI"] != old[i]["namespaceURI"])
        {
            return Err("unexpected namespace".into());
        }
        if let Some(state) = row.get("formState")
            && (!matches!(
                tag,
                "SELECT"
                    | "INPUT"
                    | "TEXTAREA"
                    | "BUTTON"
                    | "OUTPUT"
                    | "FIELDSET"
                    | "FORM"
                    | "OBJECT"
            ) || row.get("namespaceURI").is_some()
                || !state.as_array().is_some_and(|flags| {
                    flags.len() == FORM_FLAGS.len()
                        && flags.iter().all(Value::is_boolean)
                        && flags[..6]
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .all(|pair| pair[0] != true || pair[1] != true)
                        && (tag == "INPUT" || (flags[6] != true && flags[7] != true))
                }))
        {
            return Err("invalid form state".into());
        }
        if let Some(selected) = row.get("optionSelected")
            && (!selected.is_boolean() || tag != "OPTION" || row.get("namespaceURI").is_some())
        {
            return Err("invalid option state".into());
        }
        if !row["attrs"]
            .as_object()
            .is_some_and(|attrs| attrs.values().all(Value::is_string))
        {
            return Err("invalid attributes".into());
        }
        for child in row["children"].as_array().ok_or("missing children")? {
            if child.is_string() || child["comment"].is_string() {
                continue;
            }
            let id = child.as_u64().ok_or("invalid slot")? as usize;
            if id == 0 || id >= rows.len() || parents[id].replace(i).is_some() {
                return Err("invalid parent".into());
            }
        }
    }
    let mut depth = vec![0usize; rows.len()];
    for i in 0..rows.len() {
        let mut path = Vec::new();
        let mut cur = Some(i);
        let mut d = 0;
        while let Some(j) = cur {
            if depth[j] > 0 {
                d = depth[j];
                break;
            }
            if path.len() >= 512 {
                return Err("cyclic or too deep DOM".into());
            }
            path.push(j);
            cur = parents[j];
        }
        if d + path.len() > 512 {
            return Err("DOM exceeds renderer depth budget".into());
        }
        for j in path.into_iter().rev() {
            d += 1;
            depth[j] = d
        }
    }
    Ok(())
}
fn reflected(k: &str) -> bool {
    matches!(
        k,
        "style"
            | "id"
            | "class"
            | "hidden"
            | "title"
            | "disabled"
            | "lang"
            | "dir"
            | "role"
            | "alt"
    ) || k.starts_with("data-")
        || k.starts_with("aria-")
}
pub(super) fn apply(
    page: &mut Page,
    ids: &mut Vec<NodeId>,
    old: &Value,
    new: &Value,
) -> Result<bool> {
    let rows = new.as_array().ok_or("missing tree")?;
    validate(old, rows)?;
    if ids.iter().any(|&id| page.doc.get_node(id).is_none()) {
        return Err("stale renderer element".into());
    }
    let mut canvas_bytes = 8 * 1024 * 1024;
    let mut frames = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if let Some(frame) = row.get("pixels") {
            if !matches!(row["tagName"].as_str(), Some("CANVAS" | "IMG")) {
                return Err("pixels on unexpected element".into());
            }
            frames.push((i, canvas_frame(frame, &mut canvas_bytes)?));
        }
    }
    let mut dom = page.doc.mutate();
    let mut changed = false;
    for row in &rows[ids.len()..] {
        let tag = row["tagName"].as_str().unwrap();
        let name = if let Some(ns) = row["namespaceURI"].as_str() {
            let (prefix, local) = tag
                .split_once(':')
                .map_or((None, tag), |(p, l)| (Some(p.into()), l));
            QualName::new(prefix, ns.into(), local.into())
        } else {
            QualName::new(None, ns!(html), tag.to_ascii_lowercase().as_str().into())
        };
        ids.push(dom.create_element(name, vec![]));
    }
    let mirrored: HashSet<_> = ids.iter().copied().collect();
    let mut rebuild = Vec::new();
    for (i, &id) in ids.iter().enumerate() {
        if let Some(flags) = rows[i]["formState"].as_array()
            && old[i]["formState"] != rows[i]["formState"]
        {
            let mask = FORM_FLAGS
                .into_iter()
                .fold(ElementState::empty(), |a, b| a | b);
            dom.doc.snapshot_node_and(id, mask, |node| {
                if let Some(el) = node.element_data_mut() {
                    // Keep native checkbox/radio paint in lockstep with
                    // the live checked bit, including before first layout.
                    if rows[i]["tagName"] == "INPUT"
                        && rows[i]["attrs"]["type"]
                            .as_str()
                            .is_some_and(|t| matches!(t, "checkbox" | "radio"))
                    {
                        el.special_data = SpecialElementData::CheckboxInput(flags[6] == true);
                    }
                    for (state, flag) in FORM_FLAGS.into_iter().zip(flags) {
                        el.element_state.set(state, flag == true);
                    }
                    node.mark_ancestors_dirty();
                }
            });
            changed = true;
        }
        // :checked follows current selectedness; [selected] follows the
        // default attribute even after the option becomes dirty.
        if let Some(state) = rows[i]["optionSelected"].as_bool()
            && old[i]["optionSelected"].as_bool() != Some(state)
        {
            dom.doc
                .snapshot_node_and(id, ElementState::CHECKED, |node| {
                    if let Some(el) = node.element_data_mut() {
                        el.element_state.set(ElementState::CHECKED, state);
                        node.mark_ancestors_dirty();
                    }
                });
            changed = true;
        }
        let attrs = rows[i]["attrs"].as_object().unwrap();
        let before = old[i]["attrs"].as_object();
        let reflected = |key: &str| {
            reflected(key)
                || (rows[i]["tagName"] == "OPTION" && matches!(key, "selected" | "value" | "label"))
                || (rows[i]["tagName"] == "SELECT" && matches!(key, "multiple" | "size"))
                || (matches!(rows[i]["tagName"].as_str(), Some("CANVAS" | "IMG"))
                    && matches!(key, "width" | "height"))
        };
        for key in before
            .into_iter()
            .flat_map(|v| v.keys())
            .filter(|k| reflected(k) && !attrs.contains_key(*k))
        {
            dom.clear_attribute(id, QualName::new(None, ns!(), key.as_str().into()));
            changed = true;
        }
        for (key, val) in attrs {
            if reflected(key) && before.and_then(|v| v.get(key)) != Some(val) {
                dom.set_attribute(
                    id,
                    QualName::new(None, ns!(), key.as_str().into()),
                    val.as_str().unwrap(),
                );
                changed = true;
            }
        }
        let list = &rows[i]["children"];
        if *list == old[i]["children"] {
            continue;
        }
        changed = true;
        let prev = old[i]["children"].as_array();
        let current = dom.child_ids(id);
        if let Some(prev) = prev
            && prev.len() == 1
            && prev[0].is_string()
            && current.len() == 1
            && list.as_array().unwrap().len() == 1
            && let Some(s) = list[0].as_str()
        {
            dom.set_node_text(current[0], s);
            continue;
        }
        // A moved element may be headed for an earlier slot. Detach from
        // every changed parent before attaching to any of them. Keep nodes
        // outside the JS mirror intact.
        for child in current {
            if mirrored.contains(&child) {
                dom.remove_node(child)
            } else if dom.doc.get_node(child).is_some_and(|n| {
                matches!(
                    n.data,
                    blitz_dom::NodeData::Text(_) | blitz_dom::NodeData::Comment { .. }
                )
            }) {
                dom.remove_and_drop_node(child);
            }
        }
        rebuild.push(i);
    }
    for i in rebuild {
        let mut list = Vec::new();
        for item in rows[i]["children"].as_array().unwrap() {
            list.push(if let Some(index) = item.as_u64() {
                ids[index as usize]
            } else if let Some(s) = item.as_str() {
                dom.create_text_node(s)
            } else {
                dom.create_comment_node(item["comment"].as_str().unwrap())
            });
        }
        if !list.is_empty() {
            dom.append_children(ids[i], &list)
        }
    }
    for (slot, frame) in frames {
        let node = dom
            .doc
            .get_node_mut(ids[slot])
            .ok_or("missing canvas node")?;
        node.element_data_mut()
            .ok_or("invalid canvas node")?
            .special_data = frame;
        node.invalidate_layout_cache();
        node.mark_damaged();
        changed = true;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_canvas_pixels_before_installing() {
        let mut remaining = 8;
        assert!(canvas_frame(&json!([1, 1, "AQIDBA=="]), &mut remaining).is_ok());
        assert_eq!(remaining, 4);
        for bad in [
            json!([0, 1, ""]),
            json!([1, 2, "AA=="]),
            json!([1, 1, "________"]),
            json!([1, 1, "AQIDBAU="]),
            json!([u64::MAX, 1, ""]),
        ] {
            let mut budget = remaining;
            assert!(canvas_frame(&bad, &mut budget).is_err());
        }
    }
    #[test]
    fn validates_form_state_before_mutation() {
        let mut row = json!({"tagName":"SELECT","attrs":{},"children":[],"formState":[true,false,false,true,true,false,false,false]});
        let check = |r| validate(&json!([]), &[r]).is_ok();
        assert!(check(row.clone()));
        for bad in [
            json!(null),
            json!([true]),
            json!([true, true, false, false, false, false, false, false]),
            json!([1, false, false, true, false, true, false, false]),
            json!([false, false, false, true, false, true, true, false]),
        ] {
            let mut bad_row = row.clone();
            bad_row["formState"] = bad;
            assert!(!check(bad_row));
        }
        row["tagName"] = json!("DIV");
        assert!(!check(row));
    }

    #[test]
    fn validates_namespace_identity_before_mutation() {
        let html = json!({"tagName":"A","attrs":{},"children":[]});
        let svg = json!({"tagName":"A","namespaceURI":"http://www.w3.org/2000/svg","attrs":{},"children":[]});
        let initial = json!([html, svg]);
        let rows = initial.as_array().unwrap();
        assert!(validate(&initial, rows).is_ok());
        assert!(validate(&json!([svg, html]), rows).is_err());
        assert!(validate(&json!([html, html]), rows).is_err());
        for bad in [json!(false), json!(42), json!(null), json!([])] {
            let mut extra = svg.clone();
            extra["namespaceURI"] = bad;
            assert!(validate(&json!([]), &[extra]).is_err());
        }
    }

    #[test]
    fn rejects_cycles_and_bad_references_before_mutation() {
        let old = json!([]);
        for children in [
            json!([0]),
            json!([2, 2]),
            json!([3]),
            json!([1]),
            json!([-1]),
            json!([null]),
        ] {
            let rows = json!([{"tagName":"HTML","attrs":{},"children":[]},{"tagName":"A","attrs":{},"children":children},{"tagName":"B","attrs":{},"children":[]}]);
            assert!(validate(&old, rows.as_array().unwrap()).is_err());
        }
        let rows = json!([{"tagName":"HTML","attrs":{},"children":[]},{"tagName":"A","attrs":{},"children":[2]},{"tagName":"B","attrs":{},"children":[1]}]);
        assert!(validate(&old, rows.as_array().unwrap()).is_err());
    }
}
