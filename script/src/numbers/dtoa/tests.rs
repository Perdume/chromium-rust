use super::*;

#[test]
#[ignore = "requires pinned V8 C++ vectors from upstream/compare-format.sh"]
fn v8_format_differential() {
    use std::io::{BufRead, BufReader};
    let file = std::fs::File::open(std::env::var_os("V8_FORMAT_VECTORS").unwrap()).unwrap();
    let mut rows = 0;
    for line in BufReader::new(file).lines() {
        let line = line.unwrap();
        let mut fields = line.split_ascii_whitespace();
        let x = f64::from_bits(fields.next().unwrap().parse().unwrap());
        let f = fields.next().unwrap().parse().unwrap();
        let p = fields.next().unwrap().parse().unwrap();
        let base = fields.next().unwrap().parse().unwrap();
        for mode in [
            Format::Radix(10),
            Format::Fixed(f),
            Format::Precision(p),
            Format::Exponential(Some(f)),
            Format::Exponential(None),
            Format::Radix(base),
        ] {
            assert_eq!(
                render(x, mode),
                fields.next().unwrap(),
                "row {rows} {x:?} {mode:?}"
            );
        }
        assert!(fields.next().is_none());
        rows += 1;
    }
    assert_eq!(rows, 100000);
    eprintln!("V8 numeric strings: {} matched", rows * 6);
}
