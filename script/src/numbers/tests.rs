use super::*;
use boa_engine::Source;

fn eval(source: &str) {
    let mut cx = Context::default();
    install(&mut cx).unwrap();
    cx.eval(Source::from_bytes(
        r#"
        function assertEquals(a,b) {
            if (!Object.is(a,b)) throw Error(String(a) + ' != ' + String(b));
        }
        function assertTrue(b){assertEquals(true,b)}
        const assertSame = assertEquals;
    "#,
    ))
    .unwrap();
    if let Err(err) = cx.eval(Source::from_bytes(source)) {
        let message = err
            .clone()
            .into_opaque(&mut cx)
            .unwrap()
            .to_string(&mut cx)
            .unwrap();
        panic!("{}\n{err}", message.to_std_string_escaped());
    }
}

#[test]
fn upstream_parse_int_float() {
    eval(include_str!("../../tests/upstream/parse-int-float.js"));
}

#[test]
fn upstream_hex_rounding() {
    // Exercise the six V8 hex literal cases through parseInt. The original
    // script itself tests the JavaScript lexer, which is still Boa's.
    let mut count = 0;
    let mut literal = "";
    for line in include_str!("../../tests/upstream/hex-parsing.js").lines() {
        if let Some((_, hex)) = line.split_once("k = 0x") {
            literal = hex.trim_end_matches(';');
        }
        if let Some(expected) = line
            .strip_prefix("assertEquals(")
            .and_then(|v| v.strip_suffix(", k);"))
        {
            assert_eq!(
                parse_int(literal.encode_utf16(), 16),
                expected.parse::<f64>().unwrap()
            );
            count += 1;
        }
    }
    assert_eq!(count, 6);
}

#[test]
fn javascript_properties_conversion_order_and_sign() {
    eval(
        r#"
        assertEquals(parseInt.length,2);
        assertEquals(parseFloat.length,1);
        assertSame(Number.parseFloat,parseFloat);
        assertSame(Number.parseInt,parseInt);
        for (let f of [parseInt,parseFloat]) {
            const desc = Object.getOwnPropertyDescriptor(Number,f.name);
            assertTrue(desc.writable && desc.configurable && !desc.enumerable);
            assertEquals(undefined,f.prototype);
            assertEquals(-0,f('-0'));
            assertEquals(0,f(-0));
            assertTrue(Number.isNaN(f()));
            assertEquals(42,f(42n));
            assertEquals(4,f('4\ud8009'));
            assertTrue(Number.isNaN(f('\ud8003')));
            let failed=false;
            try { f(Symbol('s')); } catch (e) { failed = e instanceof TypeError; }
            assertTrue(failed);
        }
        let log = '';
        let base = { valueOf(){log+='b';return 4294967312.5;} };
        let input = { toString(){log+='s';return 'ff';} };
        assertEquals(255,parseInt(input,base));
        assertEquals('sb',log);
        assertEquals(-0,parseInt(-0.01));
        assertEquals(1,parseInt(1e-7));
        assertEquals(0,parseFloat('0b10'));
        assertEquals(-Infinity,parseFloat('-Infinity!'));
        assertTrue(Number.isNaN(parseFloat('Im123')));
    "#,
    );
}

#[test]
fn accepts_only_ecmascript_space_and_valid_prefixes() {
    assert_eq!(
        (0..=u16::MAX)
            .filter(|&c| chromium_number::whitespace(c))
            .count(),
        25
    );
    for ws in [
        "\u{feff}", "\n\u{a0}", "\u{2028}", "\u{3000}", "\u{2007}", "\u{b}",
    ] {
        assert_eq!(parse_int(format!("{ws}-0x2f_3").encode_utf16(), 0), -47.);
        assert_eq!(
            parse_float(format!("{ws}+12.25e-1foo").encode_utf16()),
            1.225
        );
    }
    for junk in [
        "",
        " ",
        ".",
        "e9",
        "-.",
        "infinity",
        "++1",
        "\u{0085}2",
        "\u{180e}1",
        "+ 3",
        "１２",
    ] {
        assert!(parse_float(junk.encode_utf16()).is_nan(), "{junk}");
    }
    for (s, expected) in [
        (".5e+", 0.5),
        ("1..", 1.),
        ("23.e4", 230000.),
        ("-2e-1x", -0.2),
        ("12_34", 12.),
        ("00.Inf", 0.),
    ] {
        assert_eq!(parse_float(s.encode_utf16()), expected, "{s}");
    }
    for (s, base) in [
        ("0x", 0),
        ("-0xz", 16),
        ("z", 35),
        ("33", 37),
        ("1", 1),
        ("1", -2),
    ] {
        assert!(parse_int(s.encode_utf16(), base).is_nan());
    }
}

#[test]
fn decimal_boundaries_and_long_ties() {
    let midpoint = "1.00000000000000011102230246251565404236316680908203125";
    for text in [
        "2.4703282292062327e-324",
        "2.4703282292062328e-324",
        "-1e-325",
        "5e-324",
        "2.2250738585072014e-308",
        "1.7976931348623157e308",
        "1.7976931348623159e308",
        "1e999999999999999999999",
        "-0.0e9999999999999999999999",
        midpoint,
        "1.00000000000000033306690738754696212708950042724609375",
    ] {
        assert_eq!(
            parse_float(text.encode_utf16()).to_bits(),
            text.parse::<f64>().unwrap().to_bits(),
            "{text}"
        );
    }
    let zeros = "0".repeat(100_000);
    assert_eq!(
        parse_float(format!("{midpoint}{zeros}1").encode_utf16()),
        1f64.next_up()
    );
    assert_eq!(parse_float(format!("1{zeros}e-100000").encode_utf16()), 1.);
    assert_eq!(parse_float(format!(".{zeros}1e100001").encode_utf16()), 1.);
    assert_eq!(parse_int(format!("{zeros}42").encode_utf16(), 10), 42.);
}

#[test]
fn power_of_two_rounding_and_carry() {
    for (hex, expected) in [
        ("20000000000001", 9007199254740992.),
        ("20000000000003", 9007199254740996.),
        ("3fffffffffffff", 18014398509481984.),
        ("2000000000000101", 2305843009213694464.),
    ] {
        assert_eq!(parse_int(hex.encode_utf16(), 16), expected);
    }
    for base in [2, 4, 8, 16, 32] {
        assert_eq!(
            parse_int("1".repeat(2048).encode_utf16(), base),
            f64::INFINITY
        );
        assert_eq!(
            parse_int("-0!".encode_utf16(), base).to_bits(),
            (-0f64).to_bits()
        );
    }
}

#[test]
#[ignore = "needs the pinned V8 sources. Run upstream/compare-numbers.sh"]
fn v8_differential() {
    use std::io::{BufReader, Read};
    fn read<const N: usize>(reader: &mut impl Read) -> [u8; N] {
        let mut buf = [0; N];
        reader.read_exact(&mut buf).unwrap();
        buf
    }
    let file = std::fs::File::open(std::env::var_os("V8_NUMBER_VECTORS").unwrap()).unwrap();
    let mut reader = BufReader::new(file);
    for index in 0..100_000 {
        let x = f64::from_ne_bytes(read(&mut reader));
        let int = i32::from_ne_bytes(read(&mut reader));
        assert_eq!(double_to_i32(x), int, "ToInt32 {index} {x}");
        let radix = i32::from_ne_bytes(read(&mut reader));
        for mode in ["parseInt", "parseFloat", "Number"] {
            let len = u32::from_ne_bytes(read(&mut reader)) as usize;
            assert!(len <= 1300);
            let mut text = vec![0; len];
            reader.read_exact(&mut text).unwrap();
            let expected = f64::from_ne_bytes(read(&mut reader));
            let units = text.iter().copied().map(u16::from);
            let actual = match mode {
                "parseInt" => parse_int(units, radix),
                "parseFloat" => parse_float(units),
                _ => chromium_number::string_to_number(units),
            };
            if !(expected.is_nan() && actual.is_nan()) {
                assert_eq!(
                    actual.to_bits(),
                    expected.to_bits(),
                    "{index} {mode} radix {radix} {:?} got {actual} expected {expected}",
                    String::from_utf8_lossy(&text)
                );
            }
        }
    }
    assert_eq!(reader.read(&mut [0]).unwrap(), 0);
    println!("V8 matched 100,000 each for DoubleToInt32, parseInt, parseFloat and StringToNumber");
}

#[test]
fn decimal_roundtrips_all_finite_binary_exponents() {
    for exponent in 0..0x7ffu64 {
        for significand in [0, 1, 0x0001_2345_6789_abcd, (1u64 << 52) - 1] {
            let bits = (exponent << 52) | significand;
            let value = f64::from_bits(bits);
            let decimal = format!("{value:e}");
            assert_eq!(
                parse_float(decimal.encode_utf16()).to_bits(),
                bits,
                "{decimal}"
            );
        }
    }
}

#[test]
fn upstream_number_formats() {
    for source in [
        include_str!("../../tests/upstream/number-tostring.js"),
        include_str!("../../tests/upstream/number-tostring-func.js"),
        include_str!("../../tests/upstream/number-tostring-small.js"),
        include_str!("../../tests/upstream/number-tostring-big-integer.js"),
        include_str!("../../tests/upstream/number-tostring-subnormal.js"),
        include_str!("../../tests/upstream/to-precision.js"),
    ] {
        eval(source);
    }
}

#[test]
fn strict_number_coercion_and_utf16() {
    eval(
        r#"
        for (const input of ['', '  ', '\uFEFF\u00a0\u2028']) assertEquals(0, Number(input));
        for (const input of ['0x', '0b', '0o', '0x+1', '0x 2', '  -0b1', '+0x2',
            '1 2', '+inf', '-infinity', 'InFinity', '+Infinity!', '0x1.1', '0b2', '0o8',
            'e4', '1e+', '0x'+'f'.repeat(2000)+'x', '1\ud800', '\u00851', '1\u0000']) {
            assertTrue(Number.isNaN(Number(input)));
            assertTrue(Number.isNaN(+input));
        }
        assertEquals(Infinity,Number(' +Infinity\u2028'));
        assertEquals(-Infinity,Number('\u2000-Infinity\t'));
        assertEquals(-0,Number('-0.000e+5'));
        assertEquals(0.5,+' +.5e0 ');
        assertEquals(1,parseFloat('1e+'));
        assertEquals(255,Number('  0Xff  '));
        assertEquals(7,Number('0O7'));
        assertEquals(9,+'0B1001');
        assertEquals('1000000000000100',(-(-'0x1000000000000081')).toString(16));
        assertEquals('1000000000000000',Number('0x1000000000000080').toString(16));
        assertEquals('5e-324',String(+'2.4703282292062328e-324'));
        assertEquals('1e+21', '' + 1e21);
    "#,
    );
}

#[test]
fn number_format_receiver_and_argument_order() {
    eval(
        r#"
        function throws(action, type) {
            try {action();} catch (e) { assertTrue(e instanceof type); return; }
            throw Error('Expected exception');
        }
        for (const name of ['toString','toFixed','toExponential','toPrecision']) {
            const f = Number.prototype[name];
            assertEquals(1,f.length);
            assertEquals(name,f.name);
            assertEquals(undefined,f.prototype);
            const d = Object.getOwnPropertyDescriptor(Number.prototype, name);
            assertTrue(d.writable && d.configurable && !d.enumerable);
            let log = '';
            const arg = {valueOf(){log+='a';return 10.9}};
            throws(()=>f.call({valueOf(){log+='x';return 1}},arg), TypeError);
            assertEquals('',log);
            assertEquals(f.call(1.25,10), f.call(new Number(1.25),arg));
            assertEquals('a',log);
            throws(()=>f.call(NaN,1n), TypeError);
            throws(()=>f.call(Infinity,Symbol()), TypeError);
            throws(()=>f.call(1,Infinity), RangeError);
            throws(()=>new f(), TypeError);
        }
        assertEquals('Infinity', Infinity.toPrecision(-1));
        assertEquals('NaN', NaN.toExponential(101));
        throws(()=>NaN.toFixed(101), RangeError);
        throws(()=>Infinity.toString(37), RangeError);
        throws(()=>0..toPrecision(null), RangeError);
        assertEquals('0.00',(-0).toFixed(2));
        assertEquals('-0.00',(-0.004).toFixed(2));
        assertEquals('2',2.4.toFixed(-0.9));
        assertEquals('1.3',1.25.toFixed(1));
        assertEquals('1.25e+0',1.25.toExponential(undefined));
        assertEquals('1e+1',9.99.toPrecision(1));
        assertEquals('0.'+'0'.repeat(100),0..toFixed(100));
        assertEquals('1.'+'0'.repeat(100)+'e+0',1..toExponential(100));
        assertEquals('1.'+'0'.repeat(99),1..toPrecision(100));
    "#,
    );
}

#[test]
fn upstream_unicode_string_to_number() {
    eval(include_str!(
        "../../tests/upstream/unicode-string-to-number.js"
    ));
}
