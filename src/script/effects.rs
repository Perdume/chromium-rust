// CSSAnimations::AnimationEventDelegate and TransitionEventDelegate queue
// events for dispatch before frame callbacks. Do not enter the worker while
// it is waiting for a measurement or a module response.
use super::*;
use blitz_traits::events::DomEventData::*;

const FRAME_US: u64 = 1_000_000 / 60;

impl Worker {
    fn take_effects(&self, page: &mut Page) -> Vec<Value> {
        let mut batch = Vec::new();
        while let Some(event) = page.doc.pop_pending_event() {
            if !self.effects {
                continue;
            }
            let (kind, name, seconds, pseudo) = match event.data {
                AnimationStart(e) => (
                    "animationstart",
                    e.animation_name,
                    e.elapsed_time,
                    e.pseudo_element,
                ),
                AnimationIteration(e) => (
                    "animationiteration",
                    e.animation_name,
                    e.elapsed_time,
                    e.pseudo_element,
                ),
                AnimationEnd(e) => (
                    "animationend",
                    e.animation_name,
                    e.elapsed_time,
                    e.pseudo_element,
                ),
                AnimationCancel(e) => (
                    "animationcancel",
                    e.animation_name,
                    e.elapsed_time,
                    e.pseudo_element,
                ),
                TransitionRun(e) => (
                    "transitionrun",
                    e.property_name,
                    e.elapsed_time,
                    e.pseudo_element,
                ),
                TransitionStart(e) => (
                    "transitionstart",
                    e.property_name,
                    e.elapsed_time,
                    e.pseudo_element,
                ),
                TransitionEnd(e) => (
                    "transitionend",
                    e.property_name,
                    e.elapsed_time,
                    e.pseudo_element,
                ),
                TransitionCancel(e) => (
                    "transitioncancel",
                    e.property_name,
                    e.elapsed_time,
                    e.pseudo_element,
                ),
                _ => continue,
            };
            if let Some(i) = self.ids.iter().position(|&id| id == event.target)
                && seconds.is_finite()
            {
                // Mirror AnimationTimeDelta's microsecond resolution.
                let time = (f64::from(seconds) * 1e6).round() / 1e6;
                batch.push(json!([i, kind, name, time, pseudo]));
            }
        }
        batch
    }

    // Interleave CSS sampling and JS only for documents observing CSS
    // events. A headless page can have an event deadline and no JS timers.
    pub(super) fn sample_until(&mut self, page: &mut Page, ms: u32) -> Result<bool> {
        let mut now = (page.doc.frame_time() - page.doc.time_origin()).as_micros() as u64;
        let end = (u64::from(ms) * 1000).max(now);
        let mut changed = false;
        for _ in 0..4096 {
            page.advance_frame(Duration::from_micros(now));
            page.resolve();
            let batch = self.take_effects(page);
            let ready = self.next_task.is_some_and(|due| due <= now);
            let sample = now == end && self.sampled_at.is_some_and(|last| last < now);
            if ready || sample || !batch.is_empty() {
                let mut request = json!({"frameUs":now,"effects":batch});
                if ready {
                    request["pumpMs"] = json!(0);
                }
                changed |= self.run(page, request)?;
                if self.waiting() || !self.loads.is_empty() {
                    return Ok(changed);
                }
                // A handler can create another effect or cancel a running one.
                continue;
            }
            if now >= end {
                return Ok(changed);
            }
            let frame = (self.effects && page.doc.needs_css_frame())
                .then(|| ((now / FRAME_US + 1) * FRAME_US).min(end));
            let Some(next) = self
                .next_task
                .into_iter()
                .chain(frame)
                .chain(self.sampled_at.map(|_| end))
                .min()
                .filter(|&n| n <= end)
            else {
                return Ok(changed);
            };
            now = next;
        }
        Err("Virtual animation task limit exceeded".into())
    }
}

pub(crate) fn live(page: &mut Page) -> bool {
    if page.scripts != Mode::Live || !page.doc.has_pending_events() || page.module_pending() {
        return false;
    }
    let Some(mut worker) = page.worker.take() else {
        return false;
    };
    let batch = worker.take_effects(page);
    let result = if batch.is_empty() {
        Ok(false)
    } else {
        worker.run(page, json!({"effects":batch}))
    };
    match result {
        Ok(changed) => {
            page.worker = Some(worker);
            changed
        }
        Err(e) => {
            page.disable_scripts();
            eprintln!("JavaScript: {e}");
            false
        }
    }
}
