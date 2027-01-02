// CSSKeyframesRule exposes both a live CSSRuleList and indexed access on
// the rule itself. Keep one public proxy per group, including after removal.
use super::*;

impl Indexed for Entry {
    fn index(target: &JsObject, i: usize, _: &mut Context) -> Option<JsValue> {
        view(target, |e| e.children.get(i).cloned().map(Into::into))
    }
    fn keys(target: &JsObject) -> (usize, Vec<JsString>) {
        (view(target, |e| e.children.len()), vec![])
    }
}

pub(super) fn public(o: &JsObject) -> JsObject {
    view(o, |e| match &e.extra {
        Extra::Frames { proxy, .. } => proxy.clone(),
        _ => o.clone(),
    })
}

pub(super) fn text(name: &str, prefixed: bool, frames: impl Iterator<Item = String>) -> String {
    let mut s = if prefixed {
        "@-webkit-keyframes "
    } else {
        "@keyframes "
    }
    .to_owned();
    // A reserved name cannot round-trip through the CSS parser as an
    // identifier. Serialize it as a CSS string, including the empty name.
    if matches!(
        name.to_ascii_lowercase().as_str(),
        "" | "none" | "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "default"
    ) {
        cssparser::serialize_string(name, &mut s).unwrap();
    } else {
        cssparser::serialize_identifier(name, &mut s).unwrap();
    }
    s.push_str(" { \n");
    for frame in frames {
        s.push_str("  ");
        s.push_str(&frame);
        s.push('\n');
    }
    s.push('}');
    s
}

fn key(input: &str) -> JsResult<Option<String>> {
    Ok(
        cssom::request(json!({"op":"keyText","css":"","value":input}))?
            .as_str()
            .map(str::to_owned),
    )
}
pub(super) fn set_key(o: &JsObject, value: &JsValue, cx: &mut Context) -> JsResult<()> {
    let input = value.to_string(cx)?.to_std_string_lossy();
    let Some(key) = key(&input)? else {
        return Err(event::exception("SyntaxError", cx)?);
    };
    edit(o, |e| e.head = key);
    dirty(o, cx);
    Ok(())
}

// StyleRuleKeyframes::FindKeyframeIndex compares the complete ordered
// selector list and searches from the last rule towards the first.
fn find<T>(items: &[T], matches: impl FnMut(&T) -> bool) -> Option<usize> {
    items.iter().rposition(matches)
}
pub(super) fn mutate(
    o: &JsObject,
    name: &str,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    let input = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
    match name {
        "appendRule" => {
            let answer = cssom::request(json!({"op":"keyframe","css":"","value":input}))?;
            if answer.is_object() {
                let item = wrapper(&answer, o, cx)?;
                edit(o, |e| e.children.push(item));
                dirty(o, cx);
            }
        }
        "deleteRule" | "findRule" => {
            let index = if let Some(key) = key(&input)? {
                view(o, |e| find(&e.children, |r| view(r, |v| v.head == key)))
            } else {
                None
            };
            if name == "findRule" {
                return Ok(nullable(index.map(|i| view(o, |e| e.children[i].clone()))));
            }
            if let Some(i) = index {
                let removed = edit(o, |e| e.children.remove(i));
                edit(&removed, |e| e.parent = None);
                dirty(o, cx);
            }
        }
        _ => return Err(invalid("Expected CSSKeyframesRule method")),
    }
    Ok(JsValue::undefined())
}

#[test]
#[ignore = "requires upstream/compare-keyframes.sh"]
fn blink_keyframes() {
    let cases = std::fs::read_to_string(std::env::var("BLINK_KEYFRAME_VECTORS").unwrap()).unwrap();
    assert_eq!(cases.lines().count(), 625);
    let bodies = ["", "left: 0px;", "opacity: 0.5;", ""];
    for line in cases.lines() {
        let fields = line.split('\t').collect::<Vec<_>>();
        let keys = &fields[1..5];
        for (i, key) in ["0%", "50%", "100%", "25%, 75%", "75%, 25%"]
            .iter()
            .enumerate()
        {
            assert_eq!(
                find(keys, |s| s == key).map_or(-1, |n| n as i32),
                fields[5 + i].parse::<i32>().unwrap()
            );
        }
        let frames = keys
            .iter()
            .zip(bodies)
            .map(|(k, body)| rule_text(k, body, false, &[]));
        assert_eq!(
            text("slide", fields[0] == "1", frames),
            fields[10].replace('|', "\n")
        );
    }
    println!("3125 lookups and 625 keyframe blocks");
}
