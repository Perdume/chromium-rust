mod cssom;
mod declarative;
mod effects;
pub(crate) mod fonts;
mod geometry;
pub(crate) use effects::live as dispatch_live_effects;
mod tree;
use crate::engine::Page;
pub(crate) use declarative::attach;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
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
    image_sources: std::collections::HashMap<NodeId, String>,
    global_click: bool,
    effects: bool,
    sampled_at: Option<u64>,
    next_task: Option<u64>,
    click_allowed: bool,
    form_get: Option<String>,
    control: Option<(NodeId, Option<String>)>,
    previous: Value,
    pending: Option<std::sync::mpsc::Receiver<Option<crate::network::LoadedScript>>>,
    refresh: bool,
    loads: Vec<(u64, Option<crate::network::FetchHandle>)>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Navigation, closing a tab and exiting all end this document's JS context.
        drop(self.child.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn control_input(page: &mut Page, id: NodeId, text: Option<String>) -> Option<String> {
    let worker = page.worker.as_mut()?;
    if worker.waiting() {
        return None;
    }
    worker.control = Some((id, text));
    evaluate(page, vec![], None);
    page.worker.as_mut()?.take_form_get()
}

pub fn evaluate(page: &mut Page, scripts: Vec<Value>, click: Option<NodeId>) -> bool {
    try_eval(page, scripts, click, None).unwrap_or_else(|e| {
        page.disable_scripts();
        eprintln!("JavaScript: {e}");
        false
    })
}

type Order = std::collections::HashMap<NodeId, usize>;
pub fn parsed(page: &mut Page, scripts: Vec<Value>, title_changed: bool, order: Order) {
    if let Err(e) = try_eval(page, scripts, None, Some((title_changed, order))) {
        page.disable_scripts();
        eprintln!("JavaScript: {e}");
    }
}

fn try_eval(
    page: &mut Page,
    scripts: Vec<Value>,
    click: Option<NodeId>,
    parsed: Option<(bool, Order)>,
) -> Result<bool> {
    if let Some(w) = page.worker.as_mut()
        && w.waiting()
    {
        // Only a viewport/visibility refresh or a click can arrive here.
        // Never send a new frame while the worker expects a module reply.
        w.refresh = true;
        return Ok(false);
    }
    let (mut worker, mut request) = match page.worker.take() {
        Some(mut w) => {
            let mut request = json!({"scripts":scripts});
            if let Some((title, order)) = parsed {
                request["parse"] = collect(page, &mut w.ids, &mut w.previous, &order)?;
                if title {
                    request["parse"]["title"] = json!(page.title);
                }
            }
            (w, request)
        }
        None => Worker::start(page, scripts)?,
    };
    worker.form_get = None;
    if let Some((id, text)) = worker.control.take()
        && let Some(index) = worker.ids.iter().position(|v| *v == id)
    {
        request["control"] = json!(index);
        request["enter"] = json!(text.is_none());
        request["edited"] = json!(text);
    }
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

pub fn resume_module(page: &mut Page) -> bool {
    let Some(mut worker) = page.worker.take() else {
        return false;
    };
    let reply = match worker.pending.as_ref().unwrap().try_recv() {
        Ok(value) => value,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
        Err(std::sync::mpsc::TryRecvError::Empty) => {
            page.worker = Some(worker);
            return false;
        }
    };
    worker.pending = None;
    let response = match reply {
        Some(loaded) => {
            let mut frame = loaded.frame(&mut page.queue.sources);
            frame["moduleResult"] = frame["code"].take();
            frame
        }
        None => json!({"moduleResult":null}),
    };
    match worker.exchange(page, response) {
        Ok(_) => {
            let refresh = !worker.waiting() && std::mem::take(&mut worker.refresh);
            page.worker = Some(worker);
            if refresh {
                evaluate(page, Vec::new(), None);
            }
        }
        Err(e) => {
            page.disable_scripts();
            eprintln!("JavaScript: {e}");
        }
    }
    true
}

pub fn fetching(page: &Page) -> bool {
    page.worker.as_ref().is_some_and(|w| !w.loads.is_empty())
}
pub fn resume_fetch(page: &mut Page) -> Result<bool> {
    use std::sync::mpsc::TryRecvError;
    let Some(worker) = page.worker.as_mut() else {
        return Ok(false);
    };
    let ready = worker.loads.iter().enumerate().find_map(|(i, (id, rx))| {
        let result = match rx.as_ref().map(|r| r.rx.try_recv()) {
            Some(Err(TryRecvError::Empty)) => return None,
            Some(Ok(Some(v))) => v,
            _ => Value::Null,
        };
        Some((i, *id, result))
    });
    let Some((i, id, mut result)) = ready else {
        return Ok(false);
    };
    let load = worker.loads.remove(i);
    if result["stream"] == true || result["chunk"].is_string() {
        // Round-robin across active downloads. One large response must not
        // prevent a second request from delivering its headers.
        worker.loads.push(load);
    }
    result["id"] = json!(id);
    let mut worker = page.worker.take().unwrap();
    worker.run(page, json!({"fetchResult":result}))?;
    page.worker = Some(worker);
    Ok(true)
}
pub fn request_fonts(page: &mut Page, usage: Value) {
    let Some(mut worker) = page.worker.take() else {
        return;
    };
    match worker.run(page, json!({"fontUsage":usage})) {
        Ok(_) => page.worker = Some(worker),
        Err(e) => {
            page.disable_scripts();
            eprintln!("JavaScript: {e}");
        }
    }
}

pub fn pump(page: &mut Page, budget_ms: u32) -> Result<bool> {
    let Some(mut worker) = page.worker.take() else {
        return Ok(false);
    };
    let changed = if !worker.waiting() && worker.effects && page.scripts == Mode::Virtual {
        worker.sample_until(page, budget_ms)?
    } else if !worker.waiting() && worker.wake_at.is_some() {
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

// Preserve the slots of existing JS objects, including open elements that a
// script detached while the tree builder was paused. Only transmit new rows
// and changed runs of children, so existing text nodes keep their identity.
fn collect(
    page: &Page,
    ids: &mut Vec<NodeId>,
    previous: &mut Value,
    order: &Order,
) -> Result<Value> {
    let old = ids.len();
    let mut indices: std::collections::HashMap<_, _> = ids
        .iter()
        .copied()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    let mut cursor = 0;
    while cursor <= ids.len() {
        let parent = if cursor == 0 {
            page.doc.root_node()
        } else {
            page.doc
                .get_node(ids[cursor - 1])
                .ok_or("stale parser element")?
        };
        cursor += 1;
        // The static renderer uses the parsed fragment directly. Never put
        // this extra, detached node into a live script realm's element list.
        let fragment = if page.scripts == Mode::Disabled {
            parent.element_data().and_then(|el| el.template_contents)
        } else {
            None
        };
        for id in parent.children.iter().copied().chain(fragment) {
            if indices.contains_key(&id)
                || !page
                    .doc
                    .get_node(id)
                    .is_some_and(|n| n.element_data().is_some())
            {
                continue;
            }
            if ids.len() >= 16384 {
                return Err("parser element budget exceeded".into());
            }
            indices.insert(id, ids.len());
            ids.push(id);
        }
    }
    let elements = previous.as_array_mut().ok_or("invalid prior document")?;
    let mut parents = Vec::new();
    let mut onclick = Vec::new();
    let mut remaining = 4_000_000usize;
    for &id in &ids[old..] {
        let node = page.doc.get_node(id).ok_or("missing element")?;
        let el = node.element_data().ok_or("invalid element")?;
        let tag = el.name.local.to_string();
        let mut attrs = serde_json::Map::new();
        let mut ordered = Vec::with_capacity(el.attrs.len());
        for a in el.attrs.iter() {
            let key: &str = a.name.local.as_ref();
            let namespace: &str = a.name.ns.as_ref();
            let qualified = a
                .name
                .prefix
                .as_ref()
                .map_or_else(|| key.to_owned(), |p| format!("{p}:{key}"));
            ordered.push(json!([namespace, qualified, a.value]));
            let left = remaining
                .checked_sub(qualified.len() + namespace.len() + a.value.len())
                .ok_or("DOM attribute budget exceeded")?;
            remaining = left;
            if namespace.is_empty() {
                attrs.insert(key.into(), json!(a.value));
            }
        }
        let mut item = json!({"attrs":attrs,"orderedAttrs":ordered,"tagName":tag.to_ascii_uppercase(),"style":{}});
        if el.name.ns != html5ever::ns!(html) {
            item["namespaceURI"] = json!(el.name.ns.to_string());
            item["tagName"] = json!(tag);
        }
        if page.scripts == Mode::Disabled {
            if let Some(idx) = el.template_contents.and_then(|id| indices.get(&id)) {
                item["fragment"] = json!(idx);
            }
        } else if let Some(fragment) = el.template_contents.and_then(|id| page.doc.get_node(id)) {
            let mut markup = String::new();
            for &child in &fragment.children {
                let Some(n) = page.doc.get_node(child) else {
                    continue;
                };
                let part = n.outer_html();
                let Some(left) = remaining.checked_sub(part.len()) else {
                    break;
                };
                remaining = left;
                markup.push_str(&part);
            }
            item["template"] = json!(markup);
        }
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
        parents.push(node.parent.and_then(|id| indices.get(&id).copied()));
        if el.has_attr(web_atoms::LocalName::from("disabled")) {
            item["disabled"] = json!(true);
        }
        elements.push(item);
    }
    let mut changes = Vec::new();
    for (i, &id) in ids.iter().enumerate() {
        let mut list = Vec::new();
        for &child in &page.doc.get_node(id).unwrap().children {
            if let Some(slot) = indices.get(&child) {
                list.push(json!(slot));
                continue;
            }
            let Some(n) = page.doc.get_node(child) else {
                continue;
            };
            let (text, comment): (&str, bool) = match &n.data {
                blitz_dom::NodeData::Text(data) => (&data.content, false),
                blitz_dom::NodeData::Comment { contents } => (contents, true),
                _ => continue,
            };
            let left = remaining
                .checked_sub(text.len())
                .ok_or("DOM text budget exceeded")?;
            remaining = left;
            list.push(if comment {
                json!({"comment":text})
            } else {
                json!(text)
            });
        }
        if old > 0 {
            let prior = elements[i]["children"]
                .as_array()
                .map_or(&[][..], Vec::as_slice);
            let start = prior.iter().zip(&list).take_while(|(a, b)| a == b).count();
            let end = prior[start..]
                .iter()
                .rev()
                .zip(list[start..].iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            if start != prior.len() || start != list.len() {
                // When the parser resumes inside an open shadow host, its
                // appended children belong after the light children in JS.
                let offset = if start == prior.len() {
                    elements[i]["lightCount"]
                        .as_u64()
                        .map_or(start, |n| n as usize)
                } else {
                    start
                };
                changes.push(json!([
                    i,
                    offset,
                    prior.len() - start - end,
                    &list[start..list.len() - end]
                ]));
            }
        }
        elements[i]["children"] = Value::Array(list);
    }
    // A script can pause with both body and a nested element still open.
    // Slots are stable identities, not the order of subsequent insertions.
    changes.sort_by_key(|c| {
        order
            .get(&ids[c[0].as_u64().unwrap() as usize])
            .copied()
            .unwrap_or(usize::MAX)
    });
    let mut rows = elements[old..].to_vec();
    if old > 0 {
        for row in &mut rows {
            row.as_object_mut().unwrap().remove("children");
        }
    }
    Ok(json!({"nodes":rows,"onclick":onclick,"parents":parents,"changes":changes}))
}

impl Worker {
    #[cfg(test)]
    pub fn pid(&self) -> u32 {
        self.child.id()
    }
    pub fn waiting(&self) -> bool {
        self.pending.is_some()
    }
    pub fn delay(&self) -> Option<Duration> {
        self.wake_at
            .map(|time| time.saturating_duration_since(Instant::now()))
    }

    pub fn take_form_get(&mut self) -> Option<String> {
        self.form_get.take()
    }
    pub fn listens(&self, id: NodeId) -> bool {
        self.global_click || self.clicks.contains(&id)
    }

    fn start(page: &Page, scripts: Vec<Value>) -> Result<(Self, Value)> {
        let mut ids = Vec::new();
        let mut previous = json!([]);
        let mut input = collect(page, &mut ids, &mut previous, &Order::new())?;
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
        input["networkEnabled"] = json!(true);
        input["userAgent"] = json!(crate::network::USER_AGENT);
        input["cssQueries"] = json!(true);
        input["cssProperties"] = cssom::names();
        input["layoutFonts"] = json!(true);
        // drain_ready may already have moved the load event into this batch.
        input["awaitWindowLoad"] =
            json!(page.queue.load_pending() || scripts.iter().any(|s| s["phase"] == "complete"));
        input["documentUrl"] = json!(page.doc.base_url().as_str());
        input["virtualTime"] = json!(page.scripts == Mode::Virtual);
        input["scripts"] = Value::Array(scripts);
        input["doctype"] = json!(page.doctype);
        input["quirks"] = json!(page.queue.quirks);
        input["title"] = json!(page.title);
        Ok((
            Self {
                wake_at: None,
                child,
                reader,
                ids,
                clicks: Vec::new(),
                image_sources: Default::default(),
                global_click: false,
                effects: false,
                sampled_at: None,
                next_task: None,
                click_allowed: true,
                form_get: None,
                control: None,
                previous,
                pending: None,
                refresh: false,
                loads: Vec::new(),
            },
            input,
        ))
    }

    fn run(&mut self, page: &mut Page, mut request: Value) -> Result<bool> {
        self.form_get = None;
        // Establish the before-change style before load handlers can change
        // classes or inline styles. No JS can run during this layout pass.
        if request["scripts"]
            .as_array()
            .is_some_and(|items| items.iter().any(|entry| entry["phase"] == "complete"))
        {
            page.resolve();
        }
        for entry in request["scripts"].as_array_mut().into_iter().flatten() {
            if let Some(raw) = entry["at"].as_u64() {
                if let Some(line) = page.queue.script_line(NodeId::from_u64(raw)) {
                    entry["line"] = json!(line);
                }
                if let Some(url) = page.queue.script_url(NodeId::from_u64(raw)) {
                    entry["base"] = json!(url.as_str());
                }
                entry["at"] = json!(self.ids.iter().position(|id| id.as_u64() == raw));
            }
        }
        let viewport = page.doc.viewport();
        let (width, height) = viewport.logical_size();
        request["visible"] = json!(page.scripts != Mode::Background);
        request["viewport"] = json!([width, height, viewport.scale()]);
        use base64::prelude::{BASE64_STANDARD, Engine as _};
        let mut images = Vec::new();
        let mut input_budget = 5_400_000usize;
        let mut remaining = 1_000_000usize;
        for (index, id) in self.ids.iter().enumerate() {
            if let Some(selected) = page.images.current.get(id) {
                let Some(rest) = remaining.checked_sub(selected.url.len()) else {
                    break;
                };
                remaining = rest;
                let (w, h) = selected.natural_size(&page.doc, *id);
                let failed = page.images.failed(&page.doc, *id, &selected.url);
                if failed || self.image_sources.get(id) != Some(&selected.url) {
                    self.image_sources.remove(id);
                }
                let mut source = None;
                if w != 0
                    && h != 0
                    && !self.image_sources.contains_key(id)
                    && let Some(bytes) = page.images.source(&selected.url)
                    && let Some(left) = input_budget.checked_sub(bytes.len().div_ceil(3) * 4)
                {
                    input_budget = left;
                    source = Some(BASE64_STANDARD.encode(bytes));
                    self.image_sources.insert(*id, selected.url.clone());
                }
                images.push(json!([index, selected.url, source, w, h, failed]));
            }
        }
        request["images"] = Value::Array(images);
        if let Some(sheets) = page.queue.sheets().and_then(|s| s.take()) {
            request["fontSheets"] = sheets;
        }
        request["base"] = json!(page.queue.base(&page.doc).as_str());
        self.exchange(page, request)
    }
    // A module lookup suspends just this document's JS turn. The GUI can
    // paint other tabs and the Rust network pool owns the actual request.
    fn exchange(&mut self, page: &mut Page, mut request: Value) -> Result<bool> {
        let trusted_input = request["click"].is_u64() || request["enter"] == true;
        let mut rejected = 0;
        let mut layout_changed = false;
        let mut layout_queries = 0;
        let mut data = loop {
            let stdin = self.child.stdin.as_mut().unwrap();
            stdin.write_all(&serde_json::to_vec(&request)?)?;
            stdin.write_all(b"\n")?;
            let mut line = String::new();
            // Never parse a truncated frame or allow an unbounded line allocation.
            if self
                .reader
                .by_ref()
                .take(16 * 1024 * 1024)
                .read_line(&mut line)?
                == 0
                || !line.ends_with('\n')
            {
                return Err("script execution stopped".into());
            }

            let mut data: Value = serde_json::from_str(&line)?;
            if page.scripts == Mode::Virtual
                && let Some(us) = data["virtualUs"].as_u64()
            {
                let bounded = us.min(u64::from(u32::MAX) * 1000);
                page.advance_frame(Duration::from_micros(bounded));
            }
            if data["fontLayout"] == true {
                layout_queries += 1;
                if layout_queries > 128 {
                    return Err("layout query limit exceeded".into());
                }
                // The worker is waiting for a reply. Apply the same checked
                // font and DOM updates as a full turn, without running JS.
                layout_changed |= page.fonts.apply(&mut data, &mut self.reader)?;
                layout_changed |= self.apply_nodes(page, data["nodes"].take())?;
                page.resolve();
                if let Some(cmd) = data.get("effectControl")
                    && cmd.get("readFrames").is_none()
                {
                    let node = data["measure"]
                        .as_u64()
                        .and_then(|n| usize::try_from(n).ok())
                        .and_then(|n| self.ids.get(n))
                        .copied()
                        .ok_or("missing effect target")?;
                    let id = cmd["id"].as_u64().ok_or("missing effect id")?;
                    let time = cmd["time"]
                        .as_f64()
                        .filter(|t| t.is_finite() && t.abs() <= 9.22e12)
                        .ok_or("invalid effect time")?;
                    let playing = cmd["playing"].as_bool().ok_or("invalid play state")?;
                    if page.doc.set_css_effect_time(node, id, time, playing) {
                        page.resolve();
                        layout_changed = true;
                    }
                }
                let usage = page.fonts.usage(&page.doc).unwrap_or_else(|| json!([]));
                request = if let Some(parts) = data.get("measureRange") {
                    json!({"usage":usage,"box":geometry::range(page,&self.ids,parts)?})
                } else if let Some(slot) = data.get("measure") {
                    let i = slot
                        .as_u64()
                        .and_then(|n| usize::try_from(n).ok())
                        .ok_or("invalid geometry index")?;
                    let id = *self.ids.get(i).ok_or("unknown geometry element")?;
                    let mut result = geometry::measure(page, &self.ids, id);
                    if let Some(effect) = data["effectControl"]["readFrames"].as_u64()
                        && result.is_object()
                    {
                        result["keyframes"] = json!(page.doc.css_keyframes(id, effect));
                    }
                    json!({"usage":usage,"box":result})
                } else {
                    usage
                };
                continue;
            }
            if let Some(query) = data.get("cssom") {
                request = cssom::reply(page, &self.ids, query);
                continue;
            }
            if let Some(query) = data.get("cssSupports") {
                request = json!(crate::blink::supports::query(query));
                continue;
            }
            let Some(fetch) = data.get("fetchModule") else {
                break data;
            };
            if let Some(rx) = page.queue.fetch_module(fetch) {
                self.pending = Some(rx);
                self.wake_at = None;
                self.click_allowed = false;
                return Ok(false);
            }
            rejected += 1;
            if rejected > 64 {
                return Err("module request limit exceeded".into());
            }
            request = json!({"moduleResult":null});
        };
        let fonts_changed = page.fonts.apply(&mut data, &mut self.reader)?;
        // Fetch can overlap other script turns. Drop abandoned responses on
        // abort or navigation without interrupting this document's event loop.
        let active = data["activeFetches"]
            .as_array()
            .ok_or("missing fetch state")?;
        self.loads
            .retain(|(id, _)| active.iter().any(|v| v.as_u64() == Some(*id)));
        for item in data["fetches"].as_array().ok_or("missing fetch list")? {
            let id = item["id"].as_u64().ok_or("missing fetch id")?;
            if self.loads.len() >= 32 {
                return Err("fetch limit exceeded".into());
            }
            let inflight = self
                .loads
                .iter()
                .filter_map(|(_, r)| r.as_ref())
                .map(|r| r.keepalive_bytes)
                .sum();
            self.loads
                .push((id, page.queue.window_fetch(item, inflight)));
        }
        let received = Instant::now();
        self.wake_at = data["nextWakeUs"]
            .as_u64()
            .and_then(|us| received.checked_add(Duration::from_micros(us)));
        let mut changed = self.apply_nodes(page, data["nodes"].take())?;
        changed |= fonts_changed || layout_changed;
        self.global_click = data["globalClick"] == true;
        self.effects = data["effects"] == true;
        self.sampled_at = data["virtualUs"]
            .as_u64()
            .filter(|_| data["sampled"] == true);
        self.next_task = data["virtualUs"]
            .as_u64()
            .zip(data["nextWakeUs"].as_u64())
            .and_then(|(now, delay)| now.checked_add(delay));
        self.click_allowed = data["clickAllowed"] == true;
        // Only a host click or Return key can hand a GET target back to
        // Page. Never use a script-provided scheme or a raw query delimiter.
        if trusted_input
            && self.click_allowed
            && let Some(action) = data["formGet"][0].as_str()
            && let Some(query) = data["formGet"][1].as_str()
            && query.len() <= 2_000_000
            && query
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"%&=+*-._".contains(&b))
            && let Ok(mut url) = page.doc.base_url().join(action)
            && matches!(url.scheme(), "http" | "https")
            && url.username().is_empty()
            && url.password().is_none()
        {
            url.set_query(Some(query));
            self.form_get = Some(url.into());
        }
        self.clicks = data["clicks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|idx| self.ids.get(idx.as_u64()? as usize).copied())
            .collect();
        if let Some(title) = data["title"].as_str() {
            let new_title: String = crate::blink::title(title).chars().take(512).collect();
            changed |= new_title != page.title;
            page.title = new_title;
        }
        Ok(changed)
    }

    fn apply_nodes(&mut self, page: &mut Page, mut nodes: Value) -> Result<bool> {
        tree::project(&self.previous, &mut nodes)?;
        let changed = tree::apply(page, &mut self.ids, &self.previous, &nodes)?;
        self.previous = nodes;
        Ok(changed)
    }
}
