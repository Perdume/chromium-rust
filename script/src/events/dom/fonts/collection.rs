// OTS ProcessTTC and ProcessTTF. Blink passes the whole collection to
// Fontations with default SkFontArguments (collection index zero).
// See upstream/NOTICES and OTS-LICENSE.
use super::{MAX_BYTES, sfnt::Sfnt};
use std::collections::BTreeSet;

pub(super) const MAX_FACES: usize = 64;
pub(super) const MAX_RECORDS: usize = 32768;

fn word(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize)
}

pub(super) fn header_len(version: usize, count: usize) -> Option<usize> {
    if !(1..=MAX_FACES).contains(&count) {
        return None;
    }
    match version {
        0x10000 => Some(12 + 4 * count),
        0x20000 => Some(24 + 4 * count),
        _ => None,
    }
}

pub(super) fn first(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() > MAX_BYTES || !data.starts_with(b"ttcf") {
        return None;
    }
    let count = word(data, 8)?;
    let header = header_len(word(data, 4)?, count)?;
    data.get(..header)?;
    let mut records_left = MAX_RECORDS;
    let mut first = None;
    // TTC offsets are absolute. Exact reuse of a table with the same tag
    // across faces is legal, partial overlaps and aliased headers are not.
    let mut spans = vec![(0, header, None)];
    for i in 0..count {
        let start = word(data, 12 + i * 4)?;
        let face = data.get(start..)?;
        let flavor = face.first_chunk::<4>()?;
        if start % 4 != 0 || !matches!(flavor, b"OTTO" | b"\0\x01\0\0" | b"true") {
            return None;
        }
        let n = u16::from_be_bytes(face.get(4..6)?.try_into().ok()?);
        if !(1..4096).contains(&n) {
            return None;
        }
        records_left = records_left.checked_sub(n as usize)?;
        let end = 12 + 16 * n as usize;
        let directory = face.get(12..end)?;
        spans.push((start, start + end, None));
        let mut seen = BTreeSet::new();
        for record in directory.as_chunks::<16>().0 {
            let tag = *record.first_chunk::<4>()?;
            let offset = word(record, 8)?;
            let size = word(record, 12)?;
            let limit = offset.checked_add(size)?;
            if !seen.insert(tag) || offset % 4 != 0 || size == 0 || limit > data.len() {
                return None;
            }
            spans.push((offset, limit, Some(tag)));
        }
        if i == 0 {
            first = Some((flavor, n, directory));
        }
    }
    spans.sort_unstable();
    for pair in spans.windows(2) {
        let [a, b] = pair else { unreachable!() };
        if b.0 < a.1 && (a != b || a.2.is_none()) {
            return None;
        }
    }
    for i in 0..count {
        super::check_face(skrifa::FontRef::from_index(data, i as u32).ok()?)?;
    }
    // A standalone SFNT keeps sibling faces out of the renderer and
    // makes both Canvas and HTML use the same selected tables.
    let (flavor, n, directory) = first?;
    let mut out = Sfnt::new(flavor, n)?;
    for record in directory.as_chunks::<16>().0 {
        let offset = word(record, 8)?;
        let size = word(record, 12)?;
        out.push(record.first_chunk()?, data.get(offset..offset + size)?)?;
    }
    out.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    const RAW: &[u8] = include_bytes!("../../../../tests/collections/Ahem-first.ttc");
    const PACKED: &[u8] = include_bytes!("../../../../tests/collections/Ahem-first.woff2");
    const SECOND: &[u8] = include_bytes!("../../../../tests/collections/Canvas-first.woff2");

    #[test]
    fn collection_faces_and_offsets() {
        for input in [RAW, PACKED, SECOND] {
            let f = super::super::File::parse(input.to_vec()).unwrap();
            assert_eq!(&f.bytes[..4], b"\0\x01\0\0");
            assert_eq!(super::super::sfnt::checksum(&f.bytes), 0xb1b0_afba);
        }
        let mut reversed = RAW.to_vec();
        reversed[12..20].rotate_left(4);
        assert_ne!(first(&reversed), first(RAW));
        let mut v2 = RAW.to_vec();
        v2[4..8].copy_from_slice(&0x20000u32.to_be_bytes());
        assert!(first(&v2).is_none()); // DSIG fields overlap the first directory
        let second = word(RAW, 16).unwrap();
        let record = second + 12;
        for (offset, new) in [
            (4, 0x30000),
            (8, 0),
            (8, 65),
            (12, 3),
            (16, word(RAW, 12).unwrap()),
            (20, RAW.len() + 4),
            (second, 0),
            (record + 8, 1),
            (record + 12, 0),
            (record + 12, u32::MAX as usize),
            (record + 16, word(RAW, record).unwrap()),
            (record + 8, word(RAW, record + 16 + 8).unwrap() + 4),
        ] {
            let mut broken = RAW.to_vec();
            broken[offset..offset + 4].copy_from_slice(&(new as u32).to_be_bytes());
            assert!(first(&broken).is_none(), "{offset} {new}");
        }
        for size in (0..RAW.len()).step_by(89) {
            assert!(first(&RAW[..size]).is_none(), "length {size}");
        }
    }

    #[test]
    #[ignore = "requires upstream/compare-woff.sh"]
    fn ots_collections() {
        fn field<'a>(data: &mut &'a [u8]) -> &'a [u8] {
            let len = word(data, 0).unwrap();
            let (field, tail) = data[4..].split_at(len);
            *data = tail;
            field
        }
        let bytes = std::fs::read(std::env::var("OTS_TTC_VECTORS").unwrap()).unwrap();
        let mut data = bytes.as_slice();
        let mut accepted = 0;
        for i in 0..216 {
            let input = field(&mut data);
            let mut expected = field(&mut data);
            let Some(sfnt) = first(input) else {
                assert!(expected.is_empty(), "unexpected rejection {i}");
                continue;
            };
            accepted += 1;
            assert_eq!(super::super::sfnt::checksum(&sfnt), 0xb1b0_afba);
            assert_eq!(&sfnt[..4], &expected[..4]);
            expected = &expected[4..];
            let count = word(&sfnt, 4).unwrap() >> 16;
            for r in sfnt[12..12 + 16 * count].as_chunks::<16>().0 {
                assert_eq!(&r[..4], &expected[..4]);
                let pos = word(r, 8).unwrap();
                let size = word(r, 12).unwrap();
                expected = &expected[4..];
                let table = field(&mut expected);
                let actual = &sfnt[pos..pos + size];
                if &r[..4] == b"head" {
                    // Standalone SFNT files have a new checksumAdjustment.
                    assert_eq!(&actual[..8], &table[..8]);
                    assert_eq!(&actual[12..], &table[12..]);
                } else {
                    assert_eq!(actual, table, "TTC case {i}");
                }
            }
            assert!(expected.is_empty());
        }
        assert_eq!(accepted, 36);
        assert!(data.is_empty());
        eprintln!("Matched OTS on 216 TTC inputs including {accepted} selected table sets");
    }
}
