// Blink animation/{timing,timing_calculations,timing_input}.cc.
// The document timeline uses milliseconds. Auto duration resolves to zero.
use super::iteration::{Direction, Phase, iteration};
use super::*;

#[derive(Clone, Debug)]
pub(super) struct Timing {
    pub delay: f64,
    pub end_delay: f64,
    pub duration: Option<f64>,
    pub count: f64,
    pub start: f64,
    pub fill: String,
    pub direction: String,
    pub easing: String,
}
impl Default for Timing {
    fn default() -> Self {
        Self {
            delay: 0.,
            end_delay: 0.,
            duration: None,
            count: 1.,
            start: 0.,
            fill: "auto".into(),
            direction: "normal".into(),
            easing: "linear".into(),
        }
    }
}
impl Timing {
    pub fn from_layout(row: &serde_json::Value) -> Self {
        let seconds = |i: usize| (row[i].as_f64().unwrap_or_default() * 1e6).round() / 1e3;
        Self {
            delay: seconds(0),
            duration: Some(seconds(1)),
            count: row[2].as_f64().unwrap_or(f64::INFINITY),
            fill: row[3].as_str().unwrap_or("none").into(),
            direction: row[4].as_str().unwrap_or("normal").into(),
            easing: row[5].as_str().unwrap_or("linear").into(),
            ..Self::default()
        }
    }
    pub fn parse(mut self, options: &JsValue, cx: &mut Context) -> JsResult<Self> {
        let get = |key: &str, cx: &mut Context| -> JsResult<JsValue> {
            if let Some(o) = options.as_object() {
                o.get(JsString::from(key), cx)
            } else if key == "duration" && !options.is_null_or_undefined() {
                Ok(options.clone())
            } else {
                Ok(JsValue::undefined())
            }
        };
        for (key, field) in [
            ("delay", &mut self.delay),
            ("endDelay", &mut self.end_delay),
            ("iterationStart", &mut self.start),
            ("iterations", &mut self.count),
        ] {
            let v = get(key, cx)?;
            if v.is_undefined() {
                continue;
            }
            let n = v.to_number(cx)?;
            if n.is_nan()
                || (!n.is_finite() && key != "iterations")
                || (n < 0. && matches!(key, "iterations" | "iterationStart"))
            {
                return Err(invalid("Invalid effect timing"));
            }
            *field = n;
        }
        let v = get("duration", cx)?;
        if !v.is_undefined() {
            if v.as_string().is_some_and(|s| s != "auto") {
                return Err(invalid("Duration must be numeric or auto"));
            }
            self.duration = if v.as_string().is_some_and(|s| s == "auto") {
                None
            } else {
                let n = v.to_number(cx)?;
                if n.is_nan() || n < 0. {
                    return Err(invalid("Invalid duration"));
                }
                Some(n)
            };
        }
        for (key, field, allowed) in [
            (
                "fill",
                &mut self.fill,
                &["auto", "none", "backwards", "forwards", "both"][..],
            ),
            (
                "direction",
                &mut self.direction,
                &["normal", "reverse", "alternate", "alternate-reverse"][..],
            ),
        ] {
            let v = get(key, cx)?;
            if !v.is_undefined() {
                let word = v.to_string(cx)?.to_std_string_lossy();
                if !allowed.contains(&word.as_str()) {
                    return Err(invalid("Invalid timing keyword"));
                }
                *field = word;
            }
        }
        let easing = get("easing", cx)?;
        if !easing.is_undefined() {
            let text = easing.to_string(cx)?.to_std_string_lossy();
            self.easing =
                super::easing::parse(&text).ok_or_else(|| invalid("Invalid timing function"))?;
        }
        Ok(self)
    }
    pub fn active(&self) -> f64 {
        let duration = self.duration.unwrap_or_default();
        if duration == 0. || self.count == 0. {
            0.
        } else {
            duration * self.count
        }
    }
    pub fn end(&self) -> f64 {
        (self.delay + self.active() + self.end_delay).max(0.)
    }
    pub fn fill(&self) -> &str {
        if self.fill == "auto" {
            "none"
        } else {
            &self.fill
        }
    }
    pub(super) fn sample(&self, mut time: f64, backward: bool) -> Option<(f64, f64)> {
        let start = self.delay.min(self.end()).max(0.);
        let end = (self.delay + self.active()).min(self.end()).max(0.);
        if (time - start).abs() <= 0.001 {
            time = start
        }
        let phase = if time < start || (backward && time == start) {
            Phase::Before
        } else {
            if (time - end).abs() <= 0.001 {
                time = end
            }
            if time > end || (!backward && time == end) {
                Phase::After
            } else {
                Phase::Active
            }
        };
        let active = match phase {
            Phase::Before if matches!(self.fill(), "backwards" | "both") => {
                (time - self.delay).max(0.)
            }
            Phase::Active => time - self.delay,
            Phase::After if matches!(self.fill(), "forwards" | "both") => {
                (time - self.delay).min(self.active()).max(0.)
            }
            _ => return None,
        };
        let direction = match self.direction.as_str() {
            "reverse" => Direction::Reverse,
            "alternate" => Direction::Alternate,
            "alternate-reverse" => Direction::AlternateReverse,
            _ => Direction::Normal,
        };
        let (index, progress) = iteration(
            phase,
            Some(active),
            self.duration.unwrap_or_default(),
            self.count,
            self.start,
            direction,
        )?;
        let reverse = match direction {
            Direction::Normal => false,
            Direction::Reverse => true,
            Direction::Alternate => index % 2. == 1.,
            Direction::AlternateReverse => index % 2. != 1.,
        };
        let before = if reverse {
            phase == Phase::After
        } else {
            phase == Phase::Before
        };
        Some((index, super::easing::apply(&self.easing, progress, before)))
    }
    pub fn dictionary(
        &self,
        computed: bool,
        local: Option<f64>,
        backward: bool,
        cx: &mut Context,
    ) -> JsValue {
        let mut out = ObjectInitializer::new(cx);
        let duration = match self.duration {
            Some(n) => JsValue::from(n),
            None if computed => 0.into(),
            None => js_string!("auto").into(),
        };
        let fill = if computed { self.fill() } else { &self.fill };
        let attrs = Attribute::all();
        out.property(js_string!("delay"), self.delay, attrs)
            .property(js_string!("endDelay"), self.end_delay, attrs)
            .property(js_string!("fill"), JsString::from(fill), attrs)
            .property(js_string!("iterationStart"), self.start, attrs)
            .property(js_string!("iterations"), self.count, attrs)
            .property(js_string!("duration"), duration, attrs)
            .property(
                js_string!("direction"),
                JsString::from(self.direction.as_str()),
                attrs,
            )
            .property(
                js_string!("easing"),
                JsString::from(self.easing.as_str()),
                attrs,
            );
        if computed {
            let sample = local.and_then(|time| self.sample(time, backward));
            let maybe = |v: Option<f64>| v.map_or_else(JsValue::null, JsValue::from);
            out.property(js_string!("endTime"), self.end(), attrs)
                .property(js_string!("activeDuration"), self.active(), attrs)
                .property(js_string!("localTime"), maybe(local), attrs)
                .property(
                    js_string!("currentIteration"),
                    maybe(sample.map(|x| x.0)),
                    attrs,
                )
                .property(js_string!("progress"), maybe(sample.map(|x| x.1)), attrs);
        }
        out.build().into()
    }
}
