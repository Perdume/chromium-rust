// Copyright 2016 the V8 project authors. All rights reserved.
// Rust port of v8/src/strings/uri.cc and the six URI builtins in
// v8/src/builtins/builtins-global.cc. See upstream/V8-LICENSE.
use boa_engine::{Context, JsArgs, JsNativeError, JsResult, JsString, JsValue, NativeFunction};

const RESERVED: &[u8] = b"#:$&+,/;=?@";
const HEX: &[u8; 16] = b"0123456789ABCDEF";
const PERCENT: u16 = b'%' as u16;

fn push_hex(out: &mut Vec<u16>, byte: u8) {
    out.push(HEX[(byte >> 4) as usize] as u16);
    out.push(HEX[(byte & 15) as usize] as u16);
}

fn two_digits(src: &[u16]) -> Option<u8> {
    let [high, low, ..] = src else { return None };
    let digit = |unit: u16| char::from_u32(unit as u32)?.to_digit(16);
    Some((digit(*high)? * 16 + digit(*low)?) as u8)
}

// JS strings are UTF-16 sequences. encodeURI rejects lone surrogates, while
// legacy escape processes each code unit independently (even unpaired ones).
fn encode(src: &[u16], whole: bool) -> Option<Vec<u16>> {
    let mut out = Vec::with_capacity(src.len());
    for ch in char::decode_utf16(src.iter().copied()) {
        let ch = ch.ok()?;
        if ch.is_ascii_alphanumeric()
            || (ch.is_ascii()
                && (b"!'()*-._~".contains(&(ch as u8)) || whole && RESERVED.contains(&(ch as u8))))
        {
            out.push(ch as u16);
        } else {
            for byte in ch.encode_utf8(&mut [0; 4]).bytes() {
                out.push(PERCENT);
                push_hex(&mut out, byte);
            }
        }
    }
    Some(out)
}

fn decode(mut src: &[u16], whole: bool) -> Option<Vec<u16>> {
    let mut out = Vec::with_capacity(src.len());
    while let Some((&first, tail)) = src.split_first() {
        if first != PERCENT {
            out.push(first);
            src = tail;
            continue;
        }
        let byte = two_digits(tail)?;
        if byte.is_ascii() {
            if whole && RESERVED.contains(&byte) {
                // Preserve both hex digits exactly, including their case.
                out.extend_from_slice(&src[..3]);
            } else {
                out.push(byte as u16);
            }
            src = &src[3..];
            continue;
        }
        let len = byte.leading_ones() as usize;
        if !(2..=4).contains(&len) {
            return None;
        }
        let mut octets = [0u8; 4];
        for octet in &mut octets[..len] {
            if src.first() != Some(&PERCENT) {
                return None;
            }
            *octet = two_digits(&src[1..])?;
            src = &src[3..];
        }
        // Reject invalid continuations, overlong forms, surrogates and values
        // above U+10FFFF while accepting a genuine encoded U+FFFD.
        out.extend(std::str::from_utf8(&octets[..len]).ok()?.encode_utf16());
    }
    Some(out)
}

fn escape(src: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(src.len());
    for &c in src {
        let byte = c as u8;
        if c < 128 && (byte.is_ascii_alphanumeric() || b"@*_+-./".contains(&byte)) {
            out.push(c);
        } else {
            out.push(PERCENT);
            if c >= 256 {
                out.push(b'u' as u16);
                push_hex(&mut out, (c >> 8) as u8);
            }
            push_hex(&mut out, byte);
        }
    }
    out
}
fn unescape(mut src: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(src.len());
    while let Some((&c, tail)) = src.split_first() {
        if c == PERCENT {
            if tail.first() == Some(&(b'u' as u16))
                && let Some(high) = two_digits(&tail[1..])
                && let Some(low) = two_digits(&tail[3..])
            {
                out.push(u16::from_be_bytes([high, low]));
                src = &tail[5..];
                continue;
            }
            if let Some(byte) = two_digits(tail) {
                out.push(byte as u16);
                src = &tail[2..];
                continue;
            }
        }
        out.push(c);
        src = tail;
    }
    out
}

pub fn install(cx: &mut Context) -> JsResult<()> {
    type Op = fn(&[u16]) -> Option<Vec<u16>>;
    let builtins: [(&str, Op); 6] = [
        ("encodeURI", |s| encode(s, true)),
        ("encodeURIComponent", |s| encode(s, false)),
        ("decodeURI", |s| decode(s, true)),
        ("decodeURIComponent", |s| decode(s, false)),
        ("escape", |s| Some(escape(s))),
        ("unescape", |s| Some(unescape(s))),
    ];
    for (name, op) in builtins {
        let f = NativeFunction::from_copy_closure(move |_, args, cx| {
            let input = args.get_or_undefined(0).to_string(cx)?;
            let units: Vec<_> = input.iter().collect();
            let result =
                op(&units).ok_or_else(|| JsNativeError::uri().with_message("URI malformed"))?;
            Ok(JsValue::from(JsString::from(result.as_slice())))
        });
        cx.register_global_builtin_callable(JsString::from(name), 1, f)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use boa_engine::Source;
    #[test]
    fn upstream_v8_mjsunit_uri() {
        let mut cx = Context::default();
        install(&mut cx).unwrap();
        let assertions = "function assertEquals(a,b){if(a!==b)throw Error(a+' != '+b)}
                        function assertTrue(b){assertEquals(true,b)}";
        cx.eval(Source::from_bytes(assertions)).unwrap();
        cx.eval(Source::from_bytes(include_str!("../tests/upstream/uri.js")))
            .unwrap();
    }
    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }
    #[test]
    fn preserves_reserved_spelling_and_rejects_malformed_utf8() {
        assert_eq!(
            decode(&units("%2f%3F%23"), true).unwrap(),
            units("%2f%3F%23")
        );
        assert_eq!(decode(&units("%2f%3F%23"), false).unwrap(), units("/?#"));
        assert_eq!(decode(&units("%EF%BF%BD"), false).unwrap(), units("�"));
        for malformed in [
            "%",
            "%2",
            "%%G",
            "%c0%80",
            "%ed%a0%80",
            "%80",
            "%f4%90%80%80",
            "%FE",
            "%c3x",
            "%e2%82",
        ] {
            assert_eq!(decode(&units(malformed), false), None);
        }
        assert!(encode(&[0xd800], false).is_none());
        assert!(encode(&[0xdc00], true).is_none());
        assert_eq!(decode(&[0xd800], true), Some(vec![0xd800]));
    }
    #[test]
    fn legacy_roundtrip_all_utf16_units() {
        let all: Vec<_> = (0..=u16::MAX).collect();
        assert_eq!(unescape(&escape(&all)), all);
        assert_eq!(unescape(&units("%U1234%uZZZZ%2")), units("%U1234%uZZZZ%2"));
        assert_eq!(escape(&units("한😀")), units("%uD55C%uD83D%uDE00"));
    }
}
