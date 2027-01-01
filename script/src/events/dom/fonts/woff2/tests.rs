use super::*;
const TEST: &[u8] = include_bytes!("../../../../../tests/woff2/CanvasTest.woff2");

#[test]
fn lengths() {
    for (b, n) in [
        (&[0][..], 0),
        (&[127], 127),
        (&[129, 0], 128),
        (&[143, 255, 255, 255, 127], u32::MAX as usize),
    ] {
        assert_eq!(Reader(b).base128(), Some(n));
    }
    for invalid in [
        &[128, 0][..],
        &[129],
        &[144, 128, 128, 128, 0],
        &[129, 128, 128, 128, 128, 0],
    ] {
        assert!(Reader(invalid).base128().is_none());
    }
    for (b, n) in [
        (&[252][..], 252),
        (&[255, 0], 253),
        (&[254, 2], 508),
        (&[253, 255, 255], 65535),
    ] {
        assert_eq!(Reader(b).ushort255(), Some(n));
    }
}

#[test]
fn reject_invalid_sizes_and_blocks() {
    for n in 0..TEST.len() {
        let mut input = TEST[..n].to_vec();
        if n >= 12 {
            input[8..12].copy_from_slice(&(n as u32).to_be_bytes());
        }
        assert!(decode(&input).is_none(), "length {n}");
    }
    for (pos, val) in [
        (4, u32::from_be_bytes(*b"ttcf")),
        (8, 0),
        (12, 0),
        (16, 0),
        (16, 4000001),
        (20, 1),
        (20, u32::MAX),
        (28, 32),
        (40, 4),
    ] {
        let mut input = TEST.to_vec();
        input[pos..pos + 4].copy_from_slice(&val.to_be_bytes());
        assert!(decode(&input).is_none(), "field {pos}");
    }
    let actual = decode(TEST).unwrap();
    assert_eq!(sfnt::checksum(&actual), 0xB1B0_AFBA);
    let mut with_private = TEST.to_vec();
    with_private.extend_from_slice(b"abc");
    with_private[8..12].copy_from_slice(&((TEST.len() + 3) as u32).to_be_bytes());
    with_private[40..44].copy_from_slice(&(TEST.len() as u32).to_be_bytes());
    with_private[44..48].copy_from_slice(&3u32.to_be_bytes());
    assert_eq!(decode(&with_private), Some(actual));
}

#[test]
fn metrics_and_glyphs() {
    let xmin = [1, -2, 3];
    for (packed, expected) in [
        (
            &[1, 0, 10, 0, 20, 0, 5][..],
            [0, 10, 0, 1, 0, 20, 255, 254, 0, 5],
        ),
        (
            &[2, 0, 10, 0, 20, 0, 6, 0, 7],
            [0, 10, 0, 6, 0, 20, 0, 7, 0, 3],
        ),
        (&[3, 0, 10, 0, 20], [0, 10, 0, 1, 0, 20, 255, 254, 0, 3]),
    ] {
        assert_eq!(metrics(packed, 2, &xmin, 10).unwrap(), expected);
    }
    for flag in [0, 4, 255] {
        assert!(metrics(&[flag, 0, 10, 0, 20, 0, 5, 0, 6, 0, 7], 2, &xmin, 10).is_none());
    }
    assert!(metrics(&[3, 0, 10, 0, 20], 0, &xmin, 6).is_none());
    assert!(metrics(&[3, 0, 10, 0, 20], 2, &xmin, 8).is_none());
    assert!(glyph::reconstruct(&[0; 36], 4).is_none());
    for data in [
        TEST,
        include_bytes!("../../../../../tests/woff2/Ahem-metrics.woff2"),
        include_bytes!("../../../../../tests/woff2/CanvasTest-raw.woff2"),
        include_bytes!("../../../../../tests/woff2/Rochester.woff2"),
    ] {
        assert!(super::super::File::parse(data.to_vec()).is_some());
    }
}

#[test]
#[ignore = "requires upstream/compare-woff2.sh"]
fn reference() {
    let data = std::fs::read(std::env::var("WOFF2_VECTORS").unwrap()).unwrap();
    let mut r = Reader(&data);
    for f in 0..=255u8 {
        for a in 0..=255u8 {
            let input = [a, a.wrapping_mul(73).wrapping_add(f), 255 - a, a ^ f];
            let mut buf = Reader(&input);
            let pair = glyph::delta(f, &mut buf).unwrap();
            assert_eq!(pair, (r.word().unwrap() as i32, r.word().unwrap() as i32));
            assert_eq!(input.len() - buf.0.len(), r.word().unwrap());
        }
    }
    let mut count = 0;
    let mut bytes = 0;
    while !r.0.is_empty() {
        let size = r.word().unwrap();
        let font = r.take(size).unwrap();
        let n = r.word().unwrap();
        let expected = r.take(n).unwrap();
        let actual = decode(font).unwrap_or_else(|| panic!("font {count}, size {size}"));
        assert_eq!(actual.len(), n, "font {count}");
        assert_eq!(
            actual.iter().zip(expected).position(|(a, b)| a != b),
            None,
            "font {count}, first byte mismatch"
        );
        bytes += n;
        count += 1;
    }
    assert!(count >= 9);
    eprintln!(
        "Matched Chromium WOFF2 on 65536 point deltas and {count} fonts ({bytes} sfnt bytes)"
    );
}

#[test]
fn transformed_outline_flags_and_truncation() {
    // One 258-point contour. The first point uses the overlap bit, then
    // the other 257 identical flags must split into two TrueType runs.
    let mut b = vec![0, 0, 0, 1, 0, 1, 0, 1];
    for n in [2u32, 2, 258, 259, 0, 4, 0] {
        b.extend_from_slice(&n.to_be_bytes());
    }
    b.extend_from_slice(&[0, 1, 255, 5]);
    b.resize(b.len() + 258 + 259 + 4, 0);
    b.push(128);
    let g = glyph::reconstruct(&b, 8).unwrap();
    assert_eq!(&g.outlines[10..18], &[1, 1, 0, 0, 0x71, 0x39, 255, 0x31]);
    assert_eq!(g.locations, [0, 0, 0, 0, 0, 0, 0, 20]);
    assert_eq!(g.xmin, [0]);
    for end in 0..b.len() {
        assert!(glyph::reconstruct(&b[..end], 8).is_none());
    }
    b[36..38].copy_from_slice(&[255, 255]);
    assert!(glyph::reconstruct(&b, 8).is_none()); // composite without a box
}

#[test]
fn invalid_directory_and_brotli() {
    for bytes in [
        &[10, 1, 0x80, 1][..],
        &[11, 4, 1],
        &[64, 2, 2],
        &[63, 1, 2, 3],
    ] {
        assert!(Table::read(&mut Reader(bytes)).is_none());
    }
    let mut r = Reader(&TEST[48..]);
    let mut size = 0;
    for _ in 0..u16::from_be_bytes([TEST[12], TEST[13]]) {
        size += Table::read(&mut r).unwrap().stored;
    }
    let length = Reader(&TEST[20..]).word().unwrap();
    let stream = r.take(length).unwrap();
    assert!(inflate(stream, size - 1).is_none());
    assert!(inflate(stream, size + 1).is_none());
    assert!(inflate(&stream[..length - 1], size).is_none());
    assert_eq!(inflate(stream, size).unwrap().len(), size);
}

#[test]
fn collection_directory_rejects_bad_indices_and_truncation() {
    let data = include_bytes!("../../../../../tests/collections/Ahem-first.woff2");
    let mut file = Reader(&data[48..]);
    for _ in 0..u16::from_be_bytes(data[12..14].try_into().unwrap()) {
        Table::read(&mut file).unwrap();
    }
    let directory = data.len() - file.0.len();
    for (offset, value) in [
        (1, 3),
        (4, 0),
        (4, 65),
        (5, 0),
        (6, 1),
        (10, 250),
        (10, data[directory + 11]),
    ] {
        let mut broken = data.to_vec();
        broken[directory + offset] = value;
        assert!(decode(&broken).is_none(), "field {offset}");
    }
    for end in directory..directory + 60 {
        let mut broken = data[..end].to_vec();
        broken[8..12].copy_from_slice(&(end as u32).to_be_bytes());
        assert!(decode(&broken).is_none());
    }
}
