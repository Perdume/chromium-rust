// CSSNumericSumValue: a term has a coefficient and a product of canonical
// units. Keep relative units distinct until their powers actually cancel.
use super::*;
use math::{Op::*, boxed, build, expression};
use std::collections::BTreeMap;
type Units = BTreeMap<&'static str, i32>;
type Terms = Vec<(Units, f64)>;

fn multiply(a: &Units, b: &Units) -> Units {
    let mut units = a.clone();
    for (&name, &power) in b {
        let entry = units.entry(name).or_default();
        *entry += power;
        if *entry == 0 {
            units.remove(name);
        }
    }
    units
}
fn single(terms: Terms) -> Option<(Units, f64)> {
    (terms.len() == 1).then(|| terms.into_iter().next().unwrap())
}

fn terms(o: &JsObject, budget: &mut usize) -> Option<Terms> {
    if let Some(u) = o.downcast_ref::<Unit>() {
        let (name, scale) = canonical(u.name);
        let mut units = Units::new();
        if name != "number" {
            units.insert(name, 1);
        }
        return Some(vec![(units, u.value * scale)]);
    }
    let e = expression(o)?;
    match e.op {
        Sum => {
            let mut out = BTreeMap::<Units, f64>::new();
            for child in &e.args {
                for (units, value) in terms(child, budget)? {
                    *out.entry(units).or_default() += value;
                }
            }
            Some(out.into_iter().collect())
        }
        Product => {
            let mut out = vec![(Units::new(), 1.)];
            for child in &e.args {
                let other = terms(child, budget)?;
                let count = out.len().checked_mul(other.len())?;
                // Distributing products over sums may grow exponentially.
                *budget = budget.checked_sub(count)?;
                let mut next = Vec::with_capacity(count);
                for (a, n) in out {
                    for (b, m) in &other {
                        next.push((multiply(&a, b), n * m));
                    }
                }
                out = next;
            }
            Some(out)
        }
        Negate => {
            let mut out = terms(&e.args[0], budget)?;
            for (_, n) in &mut out {
                *n = -*n;
            }
            Some(out)
        }
        Invert => {
            let (mut units, n) = single(terms(&e.args[0], budget)?)?;
            for power in units.values_mut() {
                *power = -*power;
            }
            Some(vec![(units, 1. / n)])
        }
        Min | Max | Clamp => {
            let (units, mut n) = single(terms(&e.args[0], budget)?)?;
            let lower = n;
            for (i, child) in e.args[1..].iter().enumerate() {
                let (other, value) = single(terms(child, budget)?)?;
                if other != units {
                    return None;
                }
                n = match e.op {
                    Min => n.min(value),
                    Max => n.max(value),
                    _ if i == 0 => value,
                    _ => lower.max(n.min(value)),
                };
            }
            Some(vec![(units, n)])
        }
    }
}
fn as_unit((units, n): (Units, f64)) -> Option<(&'static str, f64)> {
    match units.len() {
        0 => Some(("number", n)),
        1 => units
            .into_iter()
            .next()
            .filter(|(_, power)| *power == 1)
            .map(|(name, _)| (name, n)),
        _ => None,
    }
}
pub(super) fn one(o: &JsObject) -> Option<(&'static str, f64)> {
    as_unit(single(terms(o, &mut 16384)?)?)
}

pub(super) fn convert(
    obj: &JsObject,
    args: &[JsValue],
    sum: bool,
    cx: &mut Context,
) -> JsResult<JsValue> {
    let args = if sum {
        args
    } else {
        std::slice::from_ref(required(args, 0)?)
    };
    let requested = args
        .iter()
        .map(|a| Ok(unit(&a.to_string(cx)?.to_std_string_lossy())))
        .collect::<JsResult<Option<Vec<_>>>>()?;
    let Some(names) = requested else {
        return Err(exception::create("SyntaxError", cx)?);
    };
    let incompatible = || invalid("Incompatible CSS units");
    if !sum {
        let name = names[0];
        let (target, b) = canonical(name);
        let (from, n) = if let Some(u) = obj.downcast_ref::<Unit>() {
            let (from, a) = canonical(u.name);
            (from, u.value * (a / b))
        } else {
            let (from, n) = one(obj).ok_or_else(incompatible)?;
            (from, n / b)
        };
        if from != target {
            return Err(incompatible());
        }
        return Ok(boxed(n, name, cx)?.into());
    }
    let mut values = terms(obj, &mut 16384)
        .and_then(|v| v.into_iter().map(as_unit).collect::<Option<Vec<_>>>())
        .ok_or_else(incompatible)?;
    let mut out = Vec::new();
    if names.is_empty() {
        values.sort_by_key(|v| v.0);
        for (name, n) in values {
            out.push(boxed(n, name, cx)?);
        }
    } else {
        for name in names {
            let (target, b) = canonical(name);
            let mut total = 0.;
            values.retain(|&(from, n)| {
                if from == target {
                    total += n / b;
                    false
                } else {
                    true
                }
            });
            out.push(boxed(total, name, cx)?);
        }
        if !values.is_empty() {
            return Err(incompatible());
        }
    }
    Ok(build(Sum, out, cx)?.into())
}
