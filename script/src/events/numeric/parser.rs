// CSSNumericValue::parse / CalcToNumericValue. Parse the CSS token stream
// without interpreting page text as JavaScript. Fold compatible literals
// while retaining relative units and the tree for unsimplified operations.
use super::*;
use cssparser::ParseError;
use math::{
    Op::{self, *},
    boxed, build,
};

pub(super) fn value(text: &str, cx: &mut Context) -> Option<JsObject> {
    if let Some(u) = parse(text) {
        return Unit::from_data(u, cx).ok();
    }
    let mut p = Parser::new(text);
    let mut parser = Calculation {
        cx,
        remaining: 4096,
    };
    let result = parser.atom(&mut p, 0)?;
    p.is_exhausted().then_some(result)
}
struct Calculation<'a> {
    cx: &'a mut Context,
    remaining: usize,
}
impl Calculation<'_> {
    fn atom(&mut self, p: &mut Parser<'_>, depth: u32) -> Option<JsObject> {
        if depth > 32 {
            return None;
        }
        self.remaining = self.remaining.checked_sub(1)?;
        p.skip_whitespace();
        let start = p.position();
        let name = match p.next().ok()? {
            Token::Function(f) => f.to_ascii_lowercase(),
            Token::ParenthesisBlock if depth > 0 => String::new(),
            Token::Number { .. } | Token::Dimension { .. } | Token::Percentage { .. }
                if depth > 0 =>
            {
                let u = parse(p.slice_from(start))?;
                return Unit::from_data(u, self.cx).ok();
            }
            _ => return None,
        };
        p.parse_nested_block(|block| {
            self.function(&name, block, depth + 1)
                .ok_or_else(ParseError::<()>::unexpected_token)
        })
        .ok()
    }
    fn function(&mut self, name: &str, p: &mut Parser<'_>, depth: u32) -> Option<JsObject> {
        let op = match name {
            "" | "calc" | "-webkit-calc" => {
                let v = self.chain(p, depth, Sum)?;
                return if depth == 1 && v.is::<Unit>() {
                    build(Sum, vec![v], self.cx).ok()
                } else {
                    Some(v)
                };
            }
            "min" => Min,
            "max" => Max,
            "clamp" => Clamp,
            _ => return None,
        };
        let mut args = vec![self.chain(p, depth, Sum)?];
        while p.try_parse(|p| p.expect_comma()).is_ok() {
            args.push(self.chain(p, depth, Sum)?);
        }
        if op == Clamp && args.len() != 3 {
            return None;
        }
        build(op, args, self.cx).ok()
    }
    fn operand(&mut self, p: &mut Parser<'_>, depth: u32, op: Op) -> Option<JsObject> {
        if op == Sum {
            self.chain(p, depth, Product)
        } else {
            self.atom(p, depth)
        }
    }
    fn chain(&mut self, p: &mut Parser<'_>, depth: u32, op: Op) -> Option<JsObject> {
        let mut args = vec![self.operand(p, depth, op)?];
        while let Ok(reverse) = p.try_parse(|p| {
            if op == Sum {
                p.expect_whitespace().map_err(|_| ())?;
            }
            let reverse = match (op, p.next().map_err(|_| ())?) {
                (Sum, Token::Delim('+')) | (Product, Token::Delim('*')) => false,
                (Sum, Token::Delim('-')) | (Product, Token::Delim('/')) => true,
                _ => return Err(()),
            };
            if op == Sum {
                p.expect_whitespace().map_err(|_| ())?;
            }
            Ok(reverse)
        }) {
            let rhs = self.operand(p, depth, op)?;
            if args.len() == 1
                && let Some((n, name)) = fold(&args[0], &rhs, op, reverse)
            {
                args[0] = boxed(n, name, self.cx).ok()?;
                continue;
            }
            args.push(if reverse {
                build(if op == Sum { Negate } else { Invert }, vec![rhs], self.cx).ok()?
            } else {
                rhs
            });
        }
        if args.len() == 1 {
            args.pop()
        } else {
            build(op, args, self.cx).ok()
        }
    }
}

fn fold(a: &JsObject, b: &JsObject, op: Op, reverse: bool) -> Option<(f64, &'static str)> {
    let x = a.downcast_ref::<Unit>()?;
    let y = b.downcast_ref::<Unit>()?;
    let (left, l) = canonical(x.name);
    let (right, r) = canonical(y.name);
    if op == Sum {
        if left != right {
            return None;
        }
        let signed = if reverse { -y.value } else { y.value };
        if x.name == y.name {
            return Some((x.value + signed, x.name));
        }
        return Some((x.value * l + signed * r, left));
    }
    if y.name == "number" {
        return Some((
            if reverse {
                x.value / y.value
            } else {
                x.value * y.value
            },
            x.name,
        ));
    }
    if reverse && left == right {
        return Some((x.value * l / (y.value * r), "number"));
    }
    if !reverse && x.name == "number" {
        return Some((x.value * y.value, y.name));
    }
    None
}
