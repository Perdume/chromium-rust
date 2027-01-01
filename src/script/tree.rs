// Treat every worker response as untrusted. Validate the whole graph before
// touching the renderer, including detached components kept for later reuse.
use super::*;
use html5ever::{QualName, ns};
use std::collections::HashSet;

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
        "id" | "class" | "hidden" | "title" | "disabled" | "lang" | "dir" | "role" | "alt"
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
    let mut dom = page.doc.mutate();
    let mut changed = false;
    for row in &rows[ids.len()..] {
        let tag = row["tagName"].as_str().unwrap().to_ascii_lowercase();
        ids.push(dom.create_element(QualName::new(None, ns!(html), tag.as_str().into()), vec![]));
    }
    let mirrored: HashSet<_> = ids.iter().copied().collect();
    let mut rebuild = Vec::new();
    for (i, &id) in ids.iter().enumerate() {
        let attrs = rows[i]["attrs"].as_object().unwrap();
        let before = old[i]["attrs"].as_object();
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
        // outside the JS mirror (parser scripts and styles) intact.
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
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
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
