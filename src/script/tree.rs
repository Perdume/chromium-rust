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
        for child in row["children"]
            .as_array()
            .ok_or("missing children")?
            .iter()
            .chain(row["shadow"].as_array().into_iter().flatten())
        {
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
// Blink FlatTreeTraversal and ScopedStyleResolver. The worker sends two
// distinct child lists on each host. Only indices into the host's own light
// children may be distributed. Validate the ownership forest before looking
// up any element, then validate the flat tree again before DOM mutation.
pub(super) fn project(old: &Value, nodes: &mut Value) -> Result<()> {
    let rows = nodes.as_array_mut().ok_or("missing tree")?;
    let mut hosts = vec![];
    for (i, row) in rows.iter().enumerate() {
        if row.get("shadowScope").is_some()
            || row.get("shadowCss").is_some()
            || row.get("lightCount").is_some()
        {
            return Err("unexpected computed shadow metadata".into());
        }
        if row.get("shadow").is_some() {
            if !row["shadow"].is_array()
                || !row["distribution"].is_array()
                || row.get("namespaceURI").is_some()
            {
                return Err("invalid shadow root".into());
            }
            hosts.push(i)
        } else if row.get("distribution").is_some() || old[i].get("shadowCss").is_some() {
            return Err("missing shadow root".into());
        }
    }
    if hosts.is_empty() {
        return Ok(());
    }
    validate(old, rows)?;
    let mut scopes = vec![None; rows.len()];
    for &host in &hosts {
        // Visit DOM order, including fallback content currently hidden by
        // assignment. Its style elements still participate in this scope.
        let mut stack = rows[host]["shadow"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .filter_map(Value::as_u64)
            .collect::<Vec<_>>();
        let mut css = Vec::new();
        while let Some(id) = stack.pop() {
            let i = id as usize;
            let row = &rows[i];
            scopes[i] = Some(host);
            let children = row["children"].as_array().unwrap();
            if row["tagName"] == "STYLE"
                && row.get("namespaceURI").is_none()
                && row["attrs"]["type"]
                    .as_str()
                    .is_none_or(|s| s.is_empty() || s.eq_ignore_ascii_case("text/css"))
            {
                let text = children
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<String>();
                css.push(json!([text, row["attrs"]["media"].as_str().unwrap_or("")]));
            }
            stack.extend(children.iter().rev().filter_map(Value::as_u64));
        }
        if let Some(sheets) = rows[host].get("adoptedShadow") {
            css.extend(
                adopted(sheets)?
                    .into_iter()
                    .map(|(text, media)| json!([text, media])),
            );
        }
        rows[host]["shadowCss"] = Value::Array(css);
    }
    for (i, scope) in scopes.iter().enumerate() {
        if let Some(host) = scope {
            rows[i]["shadowScope"] = json!(host)
        }
    }
    let mut used = HashSet::new();
    for host in hosts {
        let map = rows[host].as_object_mut().unwrap();
        let shadow = map.remove("shadow").unwrap();
        let distribution = map.remove("distribution").unwrap();
        let light = map.insert("children".into(), shadow).unwrap();
        let mut light = light
            .as_array()
            .unwrap()
            .iter()
            .map(Some)
            .collect::<Vec<_>>();
        map.insert("lightCount".into(), json!(light.len()));
        for entry in distribution.as_array().unwrap() {
            let dest = entry[0].as_u64().ok_or("missing shadow slot")? as usize;
            if scopes.get(dest) != Some(&Some(host))
                || !used.insert(dest)
                || rows[dest]["tagName"] != "SLOT"
                || rows[dest].get("namespaceURI").is_some()
                || rows[dest].get("shadowCss").is_some()
            {
                return Err("invalid shadow slot".into());
            }
            let positions = entry[1]
                .as_array()
                .filter(|list| !list.is_empty())
                .ok_or("empty slot assignment")?;
            let mut list = Vec::with_capacity(positions.len());
            for index in positions {
                let pos = index.as_u64().ok_or("invalid light index")? as usize;
                let child = light
                    .get_mut(pos)
                    .and_then(Option::take)
                    .filter(|c| c.is_string() || c.is_u64())
                    .ok_or("invalid slot assignment")?;
                list.push(child.clone());
            }
            rows[dest]["children"] = Value::Array(list);
        }
    }
    Ok(())
}

fn adopted(sheets: &Value) -> Result<Vec<(&str, &str)>> {
    let list = sheets.as_array().ok_or("invalid adopted stylesheets")?;
    if list.len() > 4096 {
        return Err("too many adopted stylesheets".into());
    }
    list.iter()
        .map(|sheet| {
            Ok((
                sheet[0].as_str().ok_or("invalid sheet")?,
                sheet[1].as_str().ok_or("invalid media")?,
            ))
        })
        .collect()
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
            | "slot"
            | "part"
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
    let changed_sheets = rows
        .first()
        .map(|row| &row["adopted"])
        .filter(|s| **s != old[0]["adopted"]);
    let mut changed = changed_sheets.is_some();
    if changed_sheets.is_some() {
        // Removing the last scripted animation can omit the private sheet
        // entirely. Still reject an explicitly malformed list from the worker.
        let sheets = rows[0]
            .get("adopted")
            .map(adopted)
            .transpose()?
            .unwrap_or_default();
        page.doc.set_adopted_styles(&sheets);
    }
    let mut dom = page.doc.mutate();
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
        if rows[i]["shadowScope"] != old[i]["shadowScope"] {
            let host = rows[i]["shadowScope"].as_u64().map(|j| ids[j as usize]);
            dom.doc.set_shadow_host(id, host);
            changed = true;
        }
        if let Some(styles) = rows[i]["shadowCss"].as_array()
            && rows[i]["shadowCss"] != old[i]["shadowCss"]
        {
            let sheets = styles
                .iter()
                .map(|sheet| (sheet[0].as_str().unwrap(), sheet[1].as_str().unwrap()))
                .collect::<Vec<_>>();
            dom.doc.set_shadow_styles(id, &sheets);
            changed = true;
        }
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
                || (matches!(rows[i]["tagName"].as_str(), Some("A" | "AREA")) && key == "href")
                || (rows[i]["tagName"] == "STYLE" && key == "media")
                || (rows[i]["tagName"] == "SLOT" && key == "name")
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
    fn shadow_fixture(k: usize) -> Value {
        let mut rows = json!([]);
        for i in 0..10 {
            let tag = if matches!(i, 6 | 7) { "SLOT" } else { "DIV" };
            rows.as_array_mut()
                .unwrap()
                .push(json!({"tagName":tag,"attrs":{},"children":[]}));
        }
        rows[0]["children"] = json!([1]);
        rows[1]["children"] = json!([2, 3, 4, 5]);
        rows[1]["shadow"] = if k & 8 == 0 {
            json!([6, 7])
        } else {
            json!([7, 6])
        };
        let mut mapping = vec![];
        for s in 0usize..2 {
            if k & (1 << s) != 0 {
                rows[6 + s]["children"] = json!([8 + s]);
            }
            let mut positions = (0..4)
                .filter(|p| (k / 16) / 3usize.pow(*p) % 3 == s + 1)
                .collect::<Vec<_>>();
            if k & 4 != 0 {
                positions.reverse();
            }
            if !positions.is_empty() {
                mapping.push(json!([6 + s, positions]));
            }
        }
        rows[1]["distribution"] = json!(mapping);
        rows
    }

    #[test]
    fn shadow_rejects_malformed_projection() {
        for (i, key, value) in [
            (1, "shadow", json!([1])),
            (1, "shadow", json!([11])),
            (1, "shadow", json!([2, 6])),
            (1, "shadow", json!([6, 6])),
            (6, "children", json!([1])),
            (6, "shadowScope", json!(1)),
            (4, "shadowCss", json!([])),
            (0, "lightCount", json!(4)),
            (1, "distribution", json!([[2, [0]]])),
            (1, "distribution", json!([[6, [0, 0]]])),
            (1, "distribution", json!([[6, [0]], [7, [0]]])),
            (1, "distribution", json!([[6, [0]], [6, [1]]])),
            (1, "distribution", json!([[7, [4]]])),
            (1, "distribution", json!([[8, [1]]])),
            (1, "distribution", json!([[7, []]])),
        ] {
            let mut bad = shadow_fixture(3);
            bad[i][key] = value;
            assert!(project(&json!([]), &mut bad).is_err(), "{i} {key}");
        }
    }

    #[test]
    #[ignore = "requires upstream/compare-flat-tree.sh"]
    fn blink_flat_tree() {
        let data = std::fs::read_to_string(std::env::var("BLINK_FLAT_VECTORS").unwrap()).unwrap();
        assert_eq!(data.lines().count(), 1296);
        for (k, line) in data.lines().enumerate() {
            let mut rows = shadow_fixture(k);
            project(&json!([]), &mut rows).unwrap();
            validate(&json!([]), rows.as_array().unwrap()).unwrap();
            let mut result = vec![k as i64];
            for i in [0, 1, 6, 7] {
                let list = rows[i]["children"].as_array().unwrap();
                for id in [list.first(), list.last()] {
                    result.push(id.and_then(Value::as_i64).unwrap_or(-1));
                }
            }
            assert_eq!(
                result,
                line.split_whitespace()
                    .map(|s| s.parse::<i64>().unwrap())
                    .collect::<Vec<_>>(),
                "case {k}"
            );
        }
    }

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
