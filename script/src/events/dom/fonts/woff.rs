// WOFF 1 container checks translated from Chromium's OTS ProcessWOFF
// and ProcessGeneric. See upstream/OTS-LICENSE. This does not sanitize
// individual OpenType tables. The resulting sfnt goes through File::parse.
use super::MAX_BYTES;
use flate2::{Decompress, FlushDecompress, Status};

fn word(bytes: &[u8], pos: usize) -> usize {
    u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize
}

struct Table<'a> {
    tag: [u8; 4],
    data: &'a [u8],
    size: usize,
}

fn checksum(padded: &[u8]) -> u32 {
    padded
        .as_chunks::<4>()
        .0
        .iter()
        .fold(0u32, |sum, b| sum.wrapping_add(u32::from_be_bytes(*b)))
}

pub(super) fn decode(bytes: &[u8]) -> Option<Vec<u8>> {
    let header = bytes.get(..44)?;
    if &header[..4] != b"wOFF"
        || bytes.len() > MAX_BYTES
        || word(header, 8) != bytes.len()
        || header[14..16] != [0, 0]
    {
        return None;
    }
    let flavor = match &header[4..8] {
        b"OTTO" => b"OTTO",
        b"true" | b"\0\x01\0\0" => b"\0\x01\0\0",
        _ => return None,
    };
    let count = u16::from_be_bytes([header[12], header[13]]);
    // sfnt searchRange and rangeShift must fit in 16 bits.
    if !(1..4096).contains(&count) {
        return None;
    }
    let size = word(header, 16);
    if size > MAX_BYTES {
        return None;
    }
    let start = 44 + usize::from(count) * 20;
    let records = bytes.get(44..start)?;
    let mut expected = 12 + usize::from(count) * 16;
    let mut tables = Vec::with_capacity(usize::from(count));
    let mut intervals = Vec::with_capacity(usize::from(count));
    for record in records.as_chunks::<20>().0 {
        let offset = word(record, 4);
        let stored = word(record, 8);
        let raw = word(record, 12);
        if offset < start || offset % 4 != 0 || stored == 0 || stored > raw || raw > size {
            return None;
        }
        let end = offset.checked_add(stored)?;
        let data = bytes.get(offset..end)?;
        intervals.push((offset, end.next_multiple_of(4)));
        expected = expected.checked_add(raw.next_multiple_of(4))?;
        if expected > size {
            return None;
        }
        tables.push(Table {
            tag: record[..4].try_into().unwrap(),
            data,
            size: raw,
        });
    }
    intervals.sort_unstable();
    if size != expected
        || intervals[0].0 != start
        || intervals.windows(2).any(|pair| pair[0].1 > pair[1].0)
    {
        return None;
    }
    let mut end = intervals.last()?.1;
    if end > bytes.len() {
        return None;
    }
    // Metadata and private blocks follow the last table, in that order.
    // Neither block is passed on to the shaper.
    for pos in [24, 36] {
        let offset = word(header, pos);
        if offset != 0 {
            let length = word(header, pos + 4);
            if offset != end || offset >= bytes.len() || length > bytes.len() - offset {
                return None;
            }
            end = (offset + length).next_multiple_of(4);
        }
    }
    if end != bytes.len().next_multiple_of(4) {
        return None;
    }
    tables.sort_unstable_by_key(|t| t.tag);
    if tables.windows(2).any(|w| w[0].tag == w[1].tag) {
        return None;
    }

    let mut out = Vec::with_capacity(size + 1);
    out.extend_from_slice(flavor);
    let exponent = count.ilog2() as u16;
    let range = 16u16 << exponent;
    for n in [count, range, exponent, 16 * count - range] {
        out.extend_from_slice(&n.to_be_bytes());
    }
    out.resize(12 + 16 * usize::from(count), 0);
    let mut adjustment = None;
    for (i, table) in tables.into_iter().enumerate() {
        let offset = out.len();
        let end = offset + table.size;
        if table.data.len() == table.size {
            out.extend_from_slice(table.data);
        } else {
            // One extra output byte distinguishes a longer stream without
            // allocating based on any length inside the compressed data.
            out.resize(end + 1, 0);
            let mut z = Decompress::new(true);
            let status = z
                .decompress(table.data, &mut out[offset..], FlushDecompress::Finish)
                .ok()?;
            if status != Status::StreamEnd || z.total_out() != table.size as u64 {
                return None;
            }
            out.truncate(end);
        }
        if &table.tag == b"head" {
            out[offset..].get_mut(8..12)?.fill(0);
            adjustment = Some(offset + 8);
        }
        out.resize(end.next_multiple_of(4), 0);
        let sum = checksum(&out[offset..]);
        let entry = 12 + 16 * i;
        out[entry..entry + 4].copy_from_slice(&table.tag);
        out[entry + 4..entry + 8].copy_from_slice(&sum.to_be_bytes());
        out[entry + 8..entry + 12].copy_from_slice(&(offset as u32).to_be_bytes());
        out[entry + 12..entry + 16].copy_from_slice(&(table.size as u32).to_be_bytes());
    }
    if let Some(pos) = adjustment {
        let value = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
        out[pos..pos + 4].copy_from_slice(&value.to_be_bytes());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    const PASS: &[u8] = include_bytes!("../../../../tests/upstream/fonts/pass.woff");

    #[test]
    fn sfnt_directory_and_checksum() {
        for bytes in [
            PASS,
            include_bytes!("../../../../tests/upstream/fonts/fail.woff"),
        ] {
            let sfnt = decode(bytes).unwrap();
            assert_eq!(checksum(&sfnt), 0xB1B0_AFBA);
            assert_eq!(&sfnt[4..12], &[0, 11, 0, 128, 0, 3, 0, 48]);
            for (record, original) in sfnt[12..]
                .as_chunks::<16>()
                .0
                .iter()
                .zip(bytes[44..264].as_chunks::<20>().0)
            {
                assert_eq!(&record[..4], &original[..4]);
                assert_eq!(word(record, 4), word(original, 16));
                assert_eq!(word(record, 12), word(original, 12));
            }
        }
    }
    #[test]
    fn rejects_truncated_overlapping_and_oversize_data() {
        for n in 0..PASS.len() {
            let mut data = PASS[..n].to_vec();
            if n >= 12 {
                data[8..12].copy_from_slice(&(n as u32).to_be_bytes())
            }
            assert!(decode(&data).is_none(), "length {n}");
        }
        for (pos, value) in [
            (16, MAX_BYTES as u32 + 1),
            (48, u32::MAX),
            (52, 0),
            (56, u32::MAX),
            (68, 376),
            (64, u32::from_be_bytes(*b"OS/2")),
        ] {
            let mut data = PASS.to_vec();
            data[pos..pos + 4].copy_from_slice(&value.to_be_bytes());
            assert!(decode(&data).is_none(), "field {pos}");
        }
        for len in [93u32, 95, 97, 101] {
            let mut data = PASS.to_vec();
            data[56..60].copy_from_slice(&len.to_be_bytes());
            let size = 3616 - 96 + len.next_multiple_of(4);
            data[16..20].copy_from_slice(&size.to_be_bytes());
            assert!(decode(&data).is_none(), "zlib size {len}");
        }
        let mut corrupt = PASS.to_vec();
        corrupt[376 + 66] ^= 1;
        assert!(decode(&corrupt).is_none());
    }

    #[test]
    #[ignore = "requires upstream/compare-woff.sh"]
    fn ots_vectors() {
        fn field<'a>(data: &mut &'a [u8]) -> &'a [u8] {
            let len = word(data, 0);
            let (head, tail) = data[4..].split_at(len);
            *data = tail;
            head
        }
        let bytes = std::fs::read(std::env::var("OTS_WOFF_VECTORS").unwrap()).unwrap();
        let mut data = bytes.as_slice();
        let mut successes = 0;
        for i in 0..20000 {
            let input = field(&mut data);
            let expected = field(&mut data);
            let mut actual = vec![];
            if let Some(sfnt) = decode(input) {
                successes += 1;
                actual.extend_from_slice(&sfnt[..4]);
                let n = u16::from_be_bytes([sfnt[4], sfnt[5]]) as usize;
                for entry in sfnt[12..12 + 16 * n].as_chunks::<16>().0 {
                    actual.extend_from_slice(&entry[..4]);
                    actual.extend_from_slice(&entry[12..16]);
                    let start = word(entry, 8);
                    actual.extend_from_slice(&sfnt[start..start + word(entry, 12)]);
                }
            }
            assert_eq!(actual, expected, "WOFF case {i}");
        }
        assert!(data.is_empty());
        assert_eq!(successes, 5000);
        eprintln!("Matched OTS on 20000 WOFF containers including {successes} decoded table sets");
    }
}
