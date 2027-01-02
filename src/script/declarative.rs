// Declarative shadow DOM with scripting disabled. Use the HTML parser's
// detached fragments, without evaluating code or starting a worker.
use super::*;
use std::collections::HashMap;
#[path = "../blink/shadow_names.rs"]
mod names;

pub(crate) fn attach(page: &mut Page) -> Result<()> {
    let mut ids = vec![];
    let mut old = json!([]);
    collect(page, &mut ids, &mut old, &Order::new())?;
    let mut nodes = old.clone();
    let mut hosts = vec![];
    for (i, row) in old.as_array().unwrap().iter().enumerate() {
        if row.get("namespaceURI").is_some() {
            continue;
        }
        let name = row["tagName"].as_str().unwrap().to_ascii_lowercase();
        if !(names::valid_host(&name) || names::custom_name(&name)) {
            continue;
        }
        for (pos, child) in row["children"].as_array().unwrap().iter().enumerate() {
            let Some(idx) = child.as_u64() else { continue };
            let template = &old[idx as usize];
            let Some(fragment) = template["fragment"].as_u64() else {
                continue;
            };
            let Some(mode) = template["attrs"]["shadowrootmode"].as_str() else {
                continue;
            };
            if !mode.eq_ignore_ascii_case("open") && !mode.eq_ignore_ascii_case("closed") {
                continue;
            }
            nodes[i]["children"].as_array_mut().unwrap().remove(pos);
            nodes[i]["shadow"] = nodes[fragment as usize]["children"].take();
            nodes[fragment as usize]["children"] = json!([]);
            hosts.push(i);
            break;
        }
    }
    for i in hosts {
        nodes[i]["distribution"] = distribute(&nodes, i);
    }
    tree::project(&old, &mut nodes)?;
    tree::apply(page, &mut ids, &old, &nodes)?;
    page.images.update(&mut page.doc);
    Ok(())
}

fn distribute(nodes: &Value, host: usize) -> Value {
    // First slot of each name in shadow tree order wins. Light text nodes
    // go to the unnamed slot. Comments never suppress fallback content.
    let mut slots = HashMap::new();
    let children = |v: &Value| {
        v.as_array()
            .unwrap()
            .iter()
            .rev()
            .filter_map(Value::as_u64)
            .collect::<Vec<_>>()
    };
    let mut stack = children(&nodes[host]["shadow"]);
    while let Some(idx) = stack.pop() {
        let row = &nodes[idx as usize];
        if row["tagName"] == "SLOT" && row.get("namespaceURI").is_none() {
            slots
                .entry(row["attrs"]["name"].as_str().unwrap_or(""))
                .or_insert(idx);
        }
        stack.extend(children(&row["children"]));
    }
    let mut assigned = std::collections::BTreeMap::<u64, Vec<usize>>::new();
    for (pos, child) in nodes[host]["children"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let name = if let Some(idx) = child.as_u64() {
            nodes[idx as usize]["attrs"]["slot"].as_str().unwrap_or("")
        } else if child.is_string() {
            ""
        } else {
            continue;
        };
        if let Some(&slot) = slots.get(name) {
            assigned.entry(slot).or_default().push(pos);
        }
    }
    json!(assigned.into_iter().collect::<Vec<_>>())
}
