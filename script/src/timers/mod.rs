// Rust translation of Blink DOMTimer, ScheduledAction, TimerBase::RunInternal
// and UniversalGlobalScope::queueMicrotask. See upstream/NOTICES and LGPL-2.1.
mod clock;
pub mod frames;
use boa_engine::{
    Context, JsArgs, JsNativeError, JsResult, JsString, JsValue, NativeFunction, Source,
    context::time::{Clock, StdClock},
    job::PromiseJob,
    js_string,
    object::{JsObject, ObjectInitializer},
    property::Attribute,
};
use clock::{TimeClamper, VirtualClock};
use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

const MAX_NESTING: u32 = 6;
const MIN_INTERVAL_US: u64 = 4_000;

type HostTask = Box<dyn Fn(&mut Context) -> JsResult<JsValue>>;

enum Action {
    Function(JsObject, Vec<JsValue>),
    Script(JsString),
    Host(HostTask),
    Dom(HostTask),
}

impl Action {
    fn execute(&self, cx: &mut Context) -> JsResult<JsValue> {
        match self {
            Self::Function(callback, args) => callback.call(&cx.global_object().into(), args, cx),
            Self::Host(task) | Self::Dom(task) => task(cx),
            Self::Script(code) => {
                // ScheduledAction::Execute compiles strings as a fresh
                // unmuted script in the target window.
                let file = if cx.downcast_module_loader::<crate::modules::Map>().is_some() {
                    crate::modules::document_url(cx)
                } else {
                    String::new()
                };
                let units = code.iter().collect::<Vec<_>>();
                let source = Source::from_utf16(&units).with_path(std::path::Path::new(&file));
                if let Err(e) = cx.eval(source) {
                    crate::events::report_at(e, &file, 1, cx);
                }
                Ok(JsValue::undefined())
            }
        }
    }
}

struct Timer {
    id: i32,
    level: u32,
    period: Option<u64>,
    action: Rc<Action>,
}

// A separate sequence keeps FIFO ordering even when IDs wrap or are reused.
pub(crate) type Key = (u64, u64);
struct Coordinator {
    clock: Option<Rc<VirtualClock>>,
    wall_origin_ms: i64,
    clamper: TimeClamper,
    frames: frames::Frames,
    origin_us: u64,
    last_id: i32,
    sequence: u64,
    level: u32,
    clamp_zero_interval: bool,
    tasks: BTreeMap<Key, Timer>,
    ids: HashMap<i32, Key>,
}

impl Coordinator {
    fn get(cx: &mut Context) -> &mut Self {
        cx.host_defined_mut().get_mut::<Self>().unwrap()
    }

    fn enqueue(&mut self, due: u64, task: Timer) {
        self.sequence += 1;
        let key = (due, self.sequence);
        self.ids.insert(task.id, key);
        self.tasks.insert(key, task);
    }

    fn schedule(&mut self, now: u64, delay_ms: i32, repeat: bool, action: Action) -> i32 {
        loop {
            self.last_id = self.last_id.checked_add(1).unwrap_or(1);
            if !self.ids.contains_key(&self.last_id) {
                break;
            }
        }
        let level = self.level.saturating_add(1);
        let mut delay = delay_ms.max(0) as u64 * 1000;
        if level > MAX_NESTING {
            delay = delay.max(MIN_INTERVAL_US);
        }
        // Chromium enables kSetIntervalWithoutClamp by default.
        if repeat && self.clamp_zero_interval {
            delay = delay.max(1000);
        }
        self.enqueue(
            now + delay,
            Timer {
                id: self.last_id,
                level,
                period: repeat.then_some(delay),
                action: Rc::new(action),
            },
        );
        self.last_id
    }

    fn deadline(&self) -> Option<u64> {
        self.tasks.first_key_value().map(|(&(due, _), _)| due)
    }

    fn next_wake(&self) -> Option<u64> {
        self.deadline()
            .into_iter()
            .chain(self.frames.deadline)
            .min()
    }

    fn take_ready(&mut self, now: u64) -> Option<Rc<Action>> {
        if self.deadline()? > now {
            return None;
        }
        let ((due, _), mut timer) = self.tasks.pop_first()?;
        self.ids.remove(&timer.id);
        self.level = timer.level;
        let Some(period) = timer.period else {
            return Some(timer.action);
        };
        // Repeat tasks must already be cancellable during callback execution.
        // Skip missed ticks, keeping the phase and at least 5% of one tick.
        let mut next = if period == 0 {
            now
        } else {
            due + (now - due + period / 20).div_ceil(period) * period
        };
        timer.level = timer.level.saturating_add(1);
        if timer.level > MAX_NESTING && period < MIN_INTERVAL_US {
            next += MIN_INTERVAL_US - period;
            timer.period = Some(MIN_INTERVAL_US);
        }
        let callback = timer.action.clone();
        self.enqueue(next, timer);
        Some(callback)
    }
}

fn schedule(args: &[JsValue], cx: &mut Context, repeat: bool) -> JsResult<JsValue> {
    let Some(handler) = args.first() else {
        return Err(JsNativeError::typ()
            .with_message("Missing timer handler")
            .into());
    };
    let action = if let Some(callback) = handler.as_callable() {
        Action::Function(callback, args.get(2..).unwrap_or_default().to_vec())
    } else {
        Action::Script(handler.to_string(cx)?)
    };
    let delay = crate::numbers::double_to_i32(args.get_or_undefined(1).to_number(cx)?);
    if matches!(&action, Action::Script(code) if code.is_empty()) {
        return Ok(0.into());
    }
    let now = elapsed(cx);
    Ok(Coordinator::get(cx)
        .schedule(now, delay, repeat, action)
        .into())
}

fn clear(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let id = crate::numbers::double_to_i32(args.get_or_undefined(0).to_number(cx)?);
    let queue = Coordinator::get(cx);
    if let Some(key) = queue.ids.remove(&id) {
        queue.tasks.remove(&key);
    }
    Ok(JsValue::undefined())
}

fn microtask(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let callback = args
        .first()
        .and_then(JsValue::as_callable)
        .ok_or_else(|| JsNativeError::typ().with_message("Expected a callable microtask"))?;
    cx.enqueue_job(
        PromiseJob::new(move |cx| {
            if let Err(e) = callback.call(&JsValue::undefined(), &[], cx) {
                crate::report_exception(e, cx);
            }
            Ok(JsValue::undefined())
        })
        .into(),
    );
    Ok(JsValue::undefined())
}

// File reads and port messages share FIFO task ordering but have no timer ID. Timers
// cannot cancel them, and they do not carry a timeout nesting level.
pub fn queue_task(cx: &mut Context, task: impl Fn(&mut Context) -> JsResult<JsValue> + 'static) {
    enqueue_action(cx, Action::Host(Box::new(task)));
}
pub fn queue_dom_task(
    cx: &mut Context,
    task: impl Fn(&mut Context) -> JsResult<JsValue> + 'static,
) -> Key {
    enqueue_action(cx, Action::Dom(Box::new(task)))
}
pub fn cancel_dom_task(cx: &mut Context, key: Key) {
    Coordinator::get(cx).tasks.remove(&key);
}

// Complete readiness is itself a DOM manipulation task. Service prior
// entries in that source, leaving later arrivals and timers for the pump.
pub fn before_complete(cx: &mut Context) -> JsResult<()> {
    let queue = Coordinator::get(cx);
    let keys: Vec<_> = queue
        .tasks
        .iter()
        .filter_map(|(key, t)| matches!(*t.action, Action::Dom(_)).then_some(*key))
        .collect();
    for key in keys {
        let Some(task) = Coordinator::get(cx).tasks.remove(&key) else {
            continue;
        };
        if let Err(e) = task.action.execute(cx) {
            crate::report_exception(e, cx);
        }
        crate::modules::checkpoint(cx)?;
    }
    Ok(())
}
fn enqueue_action(cx: &mut Context, action: Action) -> Key {
    let now = elapsed(cx);
    let queue = Coordinator::get(cx);
    queue.sequence += 1;
    queue.tasks.insert(
        (now, queue.sequence),
        Timer {
            id: 0,
            level: 0,
            period: None,
            action: Rc::new(action),
        },
    );
    (now, queue.sequence)
}

fn elapsed(cx: &Context) -> u64 {
    let now = (cx.clock().now().nanos_since_epoch() / 1000) as u64;
    now - cx.get_data::<Coordinator>().unwrap().origin_us
}

// Internal microseconds on the manual clock. Do not expose these through
// the web-facing, coarsened performance or animation frame timestamps.
pub fn sample_frame(cx: &Context, us: u64) {
    if let Some(clock) = cx.get_data::<Coordinator>().and_then(|c| c.clock.as_ref()) {
        clock.advance_to(us);
    }
}

pub fn virtual_elapsed(cx: &Context) -> Option<u64> {
    cx.get_data::<Coordinator>()?.clock.as_ref()?;
    Some(elapsed(cx))
}

pub fn timestamp(cx: &Context) -> f64 {
    cx.get_data::<Coordinator>()
        .unwrap()
        .clamper
        .milliseconds(elapsed(cx))
}

pub fn next_delay(cx: &Context) -> Option<u64> {
    let due = cx.get_data::<Coordinator>()?.next_wake()?;
    Some(due.saturating_sub(elapsed(cx)))
}

// Only a headless document receives a virtual deadline. The live event loop
// yields to input and painting after a bounded slice, even with a busy queue.
pub fn pump(cx: &mut Context, budget_ms: u32) -> JsResult<()> {
    let clock = Coordinator::get(cx).clock.clone();
    let end = if clock.is_some() {
        (u64::from(budget_ms) * 1000).max(elapsed(cx))
    } else {
        elapsed(cx) + 4000
    };
    let limit = if clock.is_some() { 4096 } else { 64 };
    for _ in 0..limit {
        let Some(due) = Coordinator::get(cx).next_wake() else {
            return Ok(());
        };
        if due > end {
            return Ok(());
        }
        let mut now = elapsed(cx);
        if let Some(clock) = &clock {
            // Hand newly scheduled I/O to the browser before advancing the
            // virtual clock to a future timeout in the same turn.
            if due > now && crate::fetch::needs_dispatch(cx) {
                return Ok(());
            }
            clock.advance_to(due);
            now = elapsed(cx);
        } else if now > end {
            return Ok(());
        }
        if due > now {
            return Ok(());
        }
        if Coordinator::get(cx).frames.deadline == Some(due) {
            frames::service(cx, now)?;
            if clock.is_none() {
                // Ship this frame to the compositor before running more tasks.
                return Ok(());
            }
            continue;
        }
        let Some(action) = Coordinator::get(cx).take_ready(now) else {
            return Ok(());
        };
        frames::task_start(cx);
        if let Err(e) = action.execute(cx) {
            crate::report_exception(e, cx);
        }
        let jobs = crate::modules::checkpoint(cx);
        Coordinator::get(cx).level = 0;
        jobs?;
    }
    if clock.is_some()
        && Coordinator::get(cx)
            .next_wake()
            .is_some_and(|due| due <= end)
    {
        return Err(JsNativeError::range()
            .with_message("Virtual task limit exceeded")
            .into());
    }
    Ok(())
}

pub fn context(virtual_time: bool) -> JsResult<Context> {
    let origin = StdClock::new().system_time_millis();
    let clock = virtual_time.then(|| Rc::new(VirtualClock::new(origin)));
    // Boa's default loader can resolve files from the working directory.
    // Both import() and static imports use our document module map.
    let builder = Context::builder()
        .host_hooks(Rc::new(crate::events::rejections::Hooks))
        .module_loader(Rc::new(crate::modules::Map::default()));
    let mut cx = if let Some(clock) = &clock {
        builder.clock(clock.clone()).build()?
    } else {
        builder.build()?
    };
    cx.insert_data(Coordinator {
        clock,
        origin_us: (cx.clock().now().nanos_since_epoch() / 1000) as u64,
        wall_origin_ms: origin,
        clamper: TimeClamper(
            getrandom::u64()
                .map_err(|_| JsNativeError::error().with_message("Could not initialize clock"))?,
        ),
        frames: Default::default(),
        last_id: 0,
        sequence: 0,
        level: 0,
        clamp_zero_interval: false,
        tasks: BTreeMap::new(),
        ids: HashMap::new(),
    });
    let performance = ObjectInitializer::new(&mut cx)
        .function(
            NativeFunction::from_fn_ptr(|_, _, cx| Ok(timestamp(cx).into())),
            js_string!("now"),
            0,
        )
        .property(
            js_string!("timeOrigin"),
            origin as f64,
            Attribute::CONFIGURABLE | Attribute::ENUMERABLE,
        )
        .build();
    cx.register_global_property(
        js_string!("performance"),
        performance,
        Attribute::CONFIGURABLE | Attribute::ENUMERABLE,
    )?;
    cx.register_global_builtin_callable(
        js_string!("setTimeout"),
        1,
        NativeFunction::from_fn_ptr(|_, a, c| schedule(a, c, false)),
    )?;
    cx.register_global_builtin_callable(
        js_string!("setInterval"),
        1,
        NativeFunction::from_fn_ptr(|_, a, c| schedule(a, c, true)),
    )?;
    for key in [js_string!("clearInterval"), js_string!("clearTimeout")] {
        cx.register_global_builtin_callable(key, 0, NativeFunction::from_fn_ptr(clear))?;
    }
    cx.register_global_builtin_callable(
        js_string!("queueMicrotask"),
        1,
        NativeFunction::from_fn_ptr(microtask),
    )?;
    frames::install(&mut cx)?;
    Ok(cx)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod frame_tests;
