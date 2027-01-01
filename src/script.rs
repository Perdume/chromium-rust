use crate::engine::Page;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

use blitz_dom::NodeId;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Disabled,
    Live,
    Background,
    Virtual,
}

pub struct Worker {
    wake_at: Option<Instant>,
    child: Child,
    reader: BufReader<ChildStdout>,
    ids: Vec<NodeId>,
    clicks: Vec<NodeId>,
    global_click: bool,
    click_allowed: bool,
    previous: Value,
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Navigation, closing a tab and exiting all end this document's JS context.
        drop(self.child.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn evaluate(page: &mut Page, scripts: Vec<Value>, click: Option<NodeId>) -> bool {
    try_eval(page, scripts, click).unwrap_or_else(|e| {
        page.worker = None;
        eprintln!("JavaScript: {e}");
        false
    })
}

fn try_eval(page: &mut Page, scripts: Vec<Value>, click: Option<NodeId>) -> Result<bool> {
    let (mut worker, mut request) = match page.worker.take() {
        Some(w) => (w, json!({"scripts":scripts})),
        None => Worker::start(page, scripts)?,
    };
    if let Some(id) = click {
        let Some(idx) = worker.ids.iter().position(|&v| v == id) else {
            page.worker = Some(worker);
            return Ok(true);
        };
        request["click"] = json!(idx);
    }
    worker.run(page, request)?;
    let allowed = worker.click_allowed;
    page.worker = Some(worker);
    Ok(allowed)
}

pub fn pump(page: &mut Page, budget_ms: u32) -> Result<bool> {
    let Some(mut worker) = page.worker.take() else {
        return Ok(false);
    };
    let changed = if worker.wake_at.is_some() {
        worker.run(page, json!({"pumpMs": budget_ms}))?
    } else {
        false
    };
    page.worker = Some(worker);
    Ok(changed)
}

#[cfg(test)]
#[path = "../tests/support/mod.rs"]
mod support;

impl Worker {
    #[cfg(test)]
    pub fn pid(&self) -> u32 {
        self.child.id()
    }
    pub fn delay(&self) -> Option<Duration> {
        self.wake_at
            .map(|time| time.saturating_duration_since(Instant::now()))
    }

    pub fn listens(&self, id: NodeId) -> bool {
        self.global_click || self.clicks.contains(&id)
    }

    fn start(page: &Page, scripts: Vec<Value>) -> Result<(Self, Value)> {
        let mut selectors = serde_json::Map::new();
        let mut elements = Vec::new();
        let mut ids = Vec::new();
        let mut indices = std::collections::HashMap::new();
        let mut parents = Vec::new();
        let mut onclick = Vec::new();
        let mut remaining = 1_000_000usize;
        for id in page
            .doc
            .query_selector_all("*")
            .unwrap_or_default()
            .into_iter()
            .take(2048)
        {
            let Some(node) = page.doc.get_node(id) else {
                continue;
            };
            let Some(el) = node.element_data() else {
                continue;
            };
            let tag = el.name.local.to_string();
            if matches!(tag.as_str(), "script" | "style" | "link" | "head") {
                continue;
            }
            let idx = ids.len();
            let key = el.attr(web_atoms::LocalName::from("id")).unwrap_or("");
            selectors.entry(&tag).or_insert(json!(idx));
            if !key.is_empty() {
                selectors.insert(format!("#{key}"), json!(idx));
            }
            for class in el
                .attr(web_atoms::LocalName::from("class"))
                .unwrap_or("")
                .split_whitespace()
            {
                selectors.entry(format!(".{class}")).or_insert(json!(idx));
            }
            // Keep the html ancestor without duplicating the full document
            // (including all script and style sources) in the IPC budget.
            let text = if tag == "html" {
                String::new()
            } else {
                node.text_content()
            };
            let Some(left) = remaining.checked_sub(text.len()) else {
                break;
            };
            remaining = left;
            let mut item = json!({"id":key,"tagName":tag.to_ascii_uppercase(),"textContent":text,"innerText":text,"style":{}});
            if el.is_html_img() {
                for name in ["srcset", "sizes"] {
                    let value = el.attr(web_atoms::LocalName::from(name)).unwrap_or("");
                    if let Some(rest) = remaining.checked_sub(value.len()) {
                        remaining = rest;
                        item[name] = json!(value);
                    }
                }
            }
            let handler = el
                .attr(web_atoms::LocalName::from("onclick"))
                .filter(|s| s.len() <= remaining);
            remaining -= handler.map_or(0, str::len);
            onclick.push(handler.map(str::to_owned));
            let mut parent = node.parent;
            while let Some(ancestor) = parent {
                if indices.contains_key(&ancestor) {
                    break;
                }
                parent = page.doc.get_node(ancestor).and_then(|n| n.parent);
            }
            parents.push(parent.and_then(|id| indices.get(&id).copied()));
            indices.insert(id, idx);
            if el.has_attr(web_atoms::LocalName::from("disabled")) {
                item["disabled"] = json!(true);
            }
            elements.push(item);
            ids.push(id);
        }
        #[cfg(test)]
        let worker = support::worker();
        #[cfg(not(test))]
        let worker = std::env::current_exe()?.with_file_name("chromium-rust-js");
        let mut child = Command::new(worker)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let reader = BufReader::new(child.stdout.take().unwrap());
        let input = json!({"virtualTime":page.scripts == Mode::Virtual,"scripts":scripts,"selectors":selectors,"nodes":elements,"parents":parents,"onclick":onclick,"title":page.title});
        Ok((
            Self {
                wake_at: None,
                child,
                reader,
                ids,
                clicks: Vec::new(),
                global_click: false,
                click_allowed: true,
                previous: Value::Array(elements),
            },
            input,
        ))
    }

    fn run(&mut self, page: &mut Page, mut request: Value) -> Result<bool> {
        let viewport = page.doc.viewport();
        let (width, height) = viewport.logical_size();
        request["visible"] = json!(page.scripts != Mode::Background);
        request["viewport"] = json!([width, height, viewport.scale()]);
        let mut images = Vec::new();
        let mut remaining = 1_000_000usize;
        for (index, id) in self.ids.iter().enumerate() {
            if let Some(selected) = page.images.current.get(id) {
                let Some(rest) = remaining.checked_sub(selected.url.len() + selected.src.len())
                else {
                    break;
                };
                remaining = rest;
                let (w, h) = selected.natural_size(&page.doc, *id);
                images.push(json!([index, selected.url, selected.src, w, h]));
            }
        }
        request["images"] = Value::Array(images);
        let stdin = self.child.stdin.as_mut().unwrap();
        stdin.write_all(&serde_json::to_vec(&request)?)?;
        stdin.write_all(b"\n")?;
        let mut line = String::new();
        if self.reader.read_line(&mut line)? == 0 {
            return Err("script execution stopped".into());
        }
        let received = Instant::now();
        let mut data: Value = serde_json::from_str(&line)?;
        self.wake_at = data["nextWakeUs"]
            .as_u64()
            .and_then(|us| received.checked_add(Duration::from_micros(us)));
        let mut changed = false;
        self.global_click = data["globalClick"] == true;
        self.click_allowed = data["clickAllowed"] == true;
        self.clicks = data["clicks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|idx| self.ids.get(idx.as_u64()? as usize).copied())
            .collect();
        if let Some(title) = data["title"].as_str() {
            let new_title: String = crate::blink::title(title).chars().take(512).collect();
            changed = new_title != page.title;
            page.title = new_title;
        }
        for (i, id) in self.ids.iter().copied().enumerate() {
            let result = &data["nodes"][i];
            if result.is_null() || page.doc.get_node(id).is_none() {
                continue;
            }
            for property in ["textContent", "innerText"] {
                if result[property] != self.previous[i][property] {
                    let value = &result[property];
                    let text = match value {
                        Value::Number(n) if n.is_f64() => n.as_f64().unwrap().to_string(),
                        Value::String(s) => s.clone(),
                        Value::Null => String::new(),
                        _ => value.to_string(),
                    };
                    changed = true;
                    page.replace_text(id, &text);
                    break;
                }
            }
            if result["style"] != self.previous[i]["style"]
                && let Some(style) = result["style"].as_object()
            {
                for (name, value) in style {
                    let css = name
                        .chars()
                        .flat_map(|c| {
                            if c.is_ascii_uppercase() {
                                vec!['-', c.to_ascii_lowercase()]
                            } else {
                                vec![c]
                            }
                        })
                        .collect::<String>();
                    if let Some(value) = value.as_str() {
                        changed = true;
                        page.doc.set_style_property(id, &css, value);
                    }
                }
            }
        }
        self.previous = data["nodes"].take();
        Ok(changed)
    }
}
