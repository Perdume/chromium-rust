// HTMLImageElement::FindBestFitImageFromPictureParent and SelectSourceURL.
// See upstream/NOTICES for copyright and licensing.
use super::srcset;
use crate::network::Resources;
use blink_media::Media;
use blitz_dom::{BaseDocument, Node, NodeId, node::ImageData};
use blitz_paint::blink::LayoutUnit;
use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};
use html5ever::{LocalName, QualName, local_name, ns};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
};

fn attr<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    node.attr(LocalName::from(name))
}

fn image_type(mime: &str) -> bool {
    matches!(
        mime.split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "" | "image/png"
            | "image/apng"
            | "image/jpeg"
            | "image/gif"
            | "image/webp"
            | "image/svg+xml"
    )
}

fn select<'a>(
    doc: &'a BaseDocument,
    img: &'a Node,
    media: Media,
    available: impl Fn(&str) -> bool,
) -> Option<srcset::Candidate<'a>> {
    let auto = attr(img, "loading")
        .is_some_and(|v| v.eq_ignore_ascii_case("lazy"))
        .then(|| {
            attr(img, "width")
                .and_then(|s| s.trim().trim_end_matches("px").parse::<f32>().ok())
                .filter(|w| *w >= 0. && w.is_finite())
                .unwrap_or(300.)
        });
    let sizes = attr(img, "sizes").unwrap_or("");
    if let Some(parent) = img.parent.and_then(|id| doc.get_node(id))
        && parent
            .element_data()
            .is_some_and(|e| e.name.local == local_name!("picture"))
    {
        for &id in &parent.children {
            if id == img.id {
                break;
            }
            let Some(source) = doc.get_node(id) else {
                continue;
            };
            if !source
                .element_data()
                .is_some_and(|e| e.name.local == local_name!("source"))
            {
                continue;
            }
            let Some(set) = attr(source, "srcset") else {
                continue;
            };
            if set.is_empty()
                || !image_type(attr(source, "type").unwrap_or(""))
                || !media.matches(attr(source, "media").unwrap_or(""))
            {
                continue;
            }
            let inherit = if auto.is_some()
                && sizes
                    .get(..4)
                    .is_some_and(|s| s.eq_ignore_ascii_case("auto"))
            {
                "auto"
            } else {
                ""
            };
            let width = media.size(attr(source, "sizes").unwrap_or(inherit), auto);
            if let Some(image) = srcset::best("", set, width, media.dpr, &available, true) {
                return Some(image);
            }
        }
    }
    let src = attr(img, "src").unwrap_or("");
    let Some(set) = attr(img, "srcset") else {
        return Some(srcset::Candidate {
            url: src,
            width: None,
            density: 1.,
        });
    };
    srcset::best(
        src,
        set,
        media.size(sizes, auto),
        media.dpr,
        &available,
        true,
    )
}

// Resource completion must be applied against the selected URL. Keep the
// authored src attribute visible to CSS and scripts outside that operation.
type Completion = Box<dyn FnOnce() -> (String, Result<Option<Bytes>, ()>) + Send>;
struct Delivery {
    clean: Arc<AtomicBool>,
    requested: String,
    handler: Box<dyn NetHandler>,
    send: mpsc::Sender<Completion>,
}
impl NetHandler for Delivery {
    fn bytes(self: Box<Self>, url: String, bytes: Bytes) {
        let Self {
            handler,
            send,
            requested,
            clean,
        } = *self;
        let source = clean.load(Ordering::Acquire).then(|| bytes.clone());
        let _ = send.send(Box::new(move || {
            handler.bytes(url, bytes);
            (requested, Ok(source))
        }));
    }
    fn error(self: Box<Self>, url: String, error: String) {
        let Self {
            handler,
            send,
            requested,
            ..
        } = *self;
        let _ = send.send(Box::new(move || {
            handler.error(url, error);
            (requested, Err(()))
        }));
    }
}
struct ImageProvider {
    pending: AtomicUsize,
    inner: Arc<Resources>,
    send: mpsc::Sender<Completion>,
}
impl NetProvider for ImageProvider {
    fn fetch(&self, doc: usize, request: Request, handler: Box<dyn NetHandler>) {
        self.pending.fetch_add(1, Ordering::Relaxed);
        let requested = request.url.to_string();
        let clean = Arc::new(AtomicBool::new(false));
        self.inner.fetch_resource(
            doc,
            request,
            Box::new(Delivery {
                clean: clean.clone(),
                requested,
                handler,
                send: self.send.clone(),
            }),
            Some(clean),
        )
    }
}
pub struct Selection {
    pub url: String,
    density: f32,
}
impl Selection {
    pub fn natural_size(&self, doc: &BaseDocument, id: NodeId) -> (u32, u32) {
        let data = doc
            .get_node(id)
            .and_then(|n| n.element_data())
            .and_then(|e| e.image_data());
        let inverse = self.density.recip();
        match data {
            Some(ImageData::Svg(svg)) => super::natural_sizing::svg_size(svg, inverse),
            Some(ImageData::Raster(raster)) => {
                let corrected =
                    |size| LayoutUnit::from_pixels(size).scale(inverse).to_int().max(0) as u32;
                (corrected(raster.width), corrected(raster.height))
            }
            _ => (0, 0),
        }
    }
}

pub struct Images {
    // Retain at most 4 MB of compressed, origin-clean source data per document.
    readable: HashMap<String, Bytes>,
    failed: HashSet<String>,
    loaded: HashSet<String>,
    pub current: HashMap<NodeId, Selection>,
    provider: Option<Arc<ImageProvider>>,
    receive: mpsc::Receiver<Completion>,
}

impl Images {
    pub fn new(resources: Option<Arc<Resources>>) -> Self {
        let (send, receive) = mpsc::channel();
        Self {
            current: HashMap::new(),
            readable: HashMap::new(),
            failed: HashSet::new(),
            loaded: HashSet::new(),
            provider: resources.map(|inner| {
                Arc::new(ImageProvider {
                    inner,
                    send,
                    pending: AtomicUsize::new(0),
                })
            }),
            receive,
        }
    }
    pub fn source(&self, url: &str) -> Option<&[u8]> {
        self.readable.get(url).map(AsRef::as_ref)
    }
    // A successful fetch can still fail in ImageHandler::parse. After
    // doc.handle_messages(), inspect the decoded resource itself, not
    // its CSS dimensions (which can round to zero for a valid image).
    pub fn failed(&self, doc: &BaseDocument, id: NodeId, url: &str) -> bool {
        self.failed.contains(url)
            || (self.loaded.contains(url)
                && !matches!(
                    doc.get_node(id)
                        .and_then(|n| n.element_data())
                        .and_then(|e| e.image_data()),
                    Some(ImageData::Raster(_) | ImageData::Svg(_))
                ))
    }
    pub fn density(&self, id: NodeId) -> f32 {
        self.current.get(&id).map_or(1., |image| image.density)
    }
    pub fn pending(&self) -> bool {
        self.provider
            .as_ref()
            .is_some_and(|provider| provider.pending.load(Ordering::Relaxed) != 0)
    }
    // ImageLoader::DensityCorrectedNaturalSize changes layout units, not
    // bitmap resolution. The full pixel dimensions must be used during paint.
    pub fn resolve(&mut self, doc: &mut BaseDocument) {
        self.apply(doc);
        let mut saved = Vec::new();
        for (&id, image) in &self.current {
            if image.density == 1. {
                continue;
            }
            let (w, h) = image.natural_size(doc, id);
            if let Some(raster) = doc
                .get_node_mut(id)
                .and_then(|n| n.element_data_mut())
                .and_then(|e| e.raster_image_data_mut())
            {
                saved.push((id, raster.width, raster.height));
                raster.width = w.max(1);
                raster.height = h.max(1);
            }
        }
        doc.resolve_at_frame_time();
        for (id, width, height) in saved {
            if let Some(raster) = doc
                .get_node_mut(id)
                .and_then(|n| n.element_data_mut())
                .and_then(|e| e.raster_image_data_mut())
            {
                raster.width = width;
                raster.height = height;
            }
        }
    }
    pub fn apply(&mut self, doc: &mut BaseDocument) {
        let mut responses = self.receive.try_iter().peekable();
        if responses.peek().is_none() {
            return;
        }
        for response in responses {
            let (requested, result) = response();
            if !requested.starts_with("data:") {
                self.readable.remove(&requested);
                if let Ok(bytes) = result {
                    self.failed.remove(&requested);
                    if let Some(bytes) = bytes
                        && self.readable.values().map(Bytes::len).sum::<usize>() + bytes.len()
                            <= 4_000_000
                        && url::Url::parse(&requested).is_ok_and(|u| {
                            matches!(u.scheme(), "https" | "http")
                                && u.origin() == doc.base_url().origin()
                        })
                    {
                        self.readable.insert(requested.clone(), bytes);
                    }
                    self.loaded.insert(requested);
                } else {
                    self.failed.insert(requested);
                }
            }
            if let Some(provider) = &self.provider {
                provider.pending.fetch_sub(1, Ordering::Relaxed);
            }
        }
        let name = QualName::new(None, ns!(), local_name!("src"));
        let mut saved = Vec::new();
        for (&id, selected) in &self.current {
            if let Some(el) = doc.get_node_mut(id).and_then(|n| n.element_data_mut()) {
                let original = el.attrs.remove(&name);
                el.attrs.set(name.clone(), &selected.url);
                saved.push((id, original));
            }
        }
        doc.handle_messages();
        for (id, original) in saved {
            if let Some(el) = doc.get_node_mut(id).and_then(|n| n.element_data_mut()) {
                el.attrs.remove(&name);
                if let Some(attribute) = original {
                    el.attrs.push(attribute);
                }
            }
        }
    }
    pub fn update(&mut self, doc: &mut BaseDocument) {
        let Some(provider) = &self.provider else {
            return;
        };
        doc.set_net_provider(provider.clone());
        let vp = doc.viewport();
        let (width, height) = vp.logical_size();
        let media = Media {
            width,
            height,
            dpr: vp.scale(),
        };
        let base = doc
            .query_selector("base[href]")
            .ok()
            .flatten()
            .and_then(|id| attr(doc.get_node(id)?, "href"))
            .and_then(|s| doc.base_url().join(s).ok())
            .filter(|u| matches!(u.scheme(), "http" | "https"))
            .unwrap_or_else(|| doc.base_url().clone());
        let name = QualName::new(None, ns!(), local_name!("src"));
        for id in doc.query_selector_all("img").unwrap_or_default() {
            let Some(node) = doc.get_node(id) else {
                continue;
            };
            let candidate = select(doc, node, media, |s| {
                base.join(s.trim())
                    .is_ok_and(|url| url.scheme() == "data" || self.loaded.contains(url.as_str()))
            });
            let density = candidate.map_or(1., |c| c.density);
            let url = candidate
                .map(|c| c.url.trim())
                .filter(|v| !v.is_empty())
                .and_then(|s| base.join(s).ok())
                .filter(|u| matches!(u.scheme(), "http" | "https" | "data"))
                .map(String::from)
                .unwrap_or_default();
            if let Some(last) = self.current.get_mut(&id)
                && last.url == url
            {
                if last.density != density
                    && let Some(node) = doc.get_node_mut(id)
                {
                    last.density = density;
                    node.invalidate_layout_cache();
                    node.mark_damaged();
                }
                continue;
            }
            let original = attr(node, "src").map(str::to_owned);
            // Use Blitz's image cache, request cancellation and layout invalidation.
            // Restore the content attribute without sending a second request.
            doc.mutate().set_attribute(id, name.clone(), &url);
            if let Some(el) = doc.get_node_mut(id).and_then(|n| n.element_data_mut()) {
                match original {
                    Some(v) => el.attrs.set(name.clone(), &v),
                    None => {
                        el.attrs.remove(&name);
                    }
                }
            }
            self.current.insert(id, Selection { url, density });
        }
        doc.set_net_provider(provider.inner.clone());
    }
}
