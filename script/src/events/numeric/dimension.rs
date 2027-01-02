// Blink css_numeric_value_type.cc. A percentage can be resolved against
// one base dimension. The hint survives even if the exponent becomes zero.
use super::*;
const NAMES: [&str; 7] = [
    "length",
    "angle",
    "time",
    "frequency",
    "resolution",
    "flex",
    "percent",
];
const PERCENT: usize = 6;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) struct Dimension {
    powers: [i32; 7],
    hint: Option<usize>,
}

impl Dimension {
    pub(super) fn unit(name: &str) -> Self {
        let mut d = Self::default();
        let base = match canonical(name).0 {
            "number" => return d,
            "percent" => PERCENT,
            "deg" => 1,
            "ms" => 2,
            "hz" => 3,
            "dppx" => 4,
            "fr" => 5,
            _ => 0,
        };
        d.powers[base] = 1;
        d
    }
    fn apply(&mut self, hint: usize) {
        self.powers[hint] += self.powers[PERCENT];
        self.powers[PERCENT] = 0;
        self.hint = Some(hint);
    }
    pub(super) fn invert(mut self) -> Self {
        self.powers = self.powers.map(|e| -e);
        self
    }
    // Every exponent is bounded by the maximum expanded node count.
    pub(super) fn combine(mut self, mut rhs: Self, product: bool) -> Option<Self> {
        match (self.hint, rhs.hint) {
            (Some(a), Some(b)) if a != b => return None,
            (Some(a), _) => rhs.apply(a),
            (_, Some(b)) => self.apply(b),
            _ => (),
        }
        if product {
            for (power, other) in self.powers.iter_mut().zip(rhs.powers) {
                *power += other;
            }
        } else {
            if let Some(i) = (0..PERCENT).find(|&i| self.powers[i] != rhs.powers[i]) {
                self.apply(i);
                rhs.apply(i);
            }
            if self.powers != rhs.powers {
                return None;
            }
        }
        Some(self)
    }
    pub(super) fn object(self, cx: &mut Context) -> JsValue {
        let mut out = ObjectInitializer::new(cx);
        for (name, n) in NAMES.into_iter().zip(self.powers) {
            if n != 0 {
                out.property(JsString::from(name), n, Attribute::all());
            }
        }
        if let Some(h) = self.hint {
            out.property(
                js_string!("percentHint"),
                JsString::from(NAMES[h]),
                Attribute::all(),
            );
        }
        out.build().into()
    }
}
