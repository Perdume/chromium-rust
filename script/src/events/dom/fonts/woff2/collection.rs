// WOFF2 ReadWOFF2Header, WriteHeaders and ReconstructFont for collections.
// Each face has a sorted directory, but offsets refer to shared table data
// in the whole TTC. See upstream/WOFF2-LICENSE.
use super::super::collection::{MAX_RECORDS, header_len};
use super::{MAX_BYTES, Reader, Table, reconstruct, sfnt};

struct Face {
    flavor: [u8; 4],
    indices: Vec<usize>,
}
pub(super) struct Collection {
    version: usize,
    faces: Vec<Face>,
    size: usize,
}

impl Collection {
    pub(super) fn read(file: &mut Reader, tables: &[Table]) -> Option<Self> {
        let version = file.word()?;
        let count = usize::from(file.ushort255()?);
        let mut size = header_len(version, count)?;
        let mut faces = Vec::with_capacity(count);
        let mut records_left = MAX_RECORDS;
        let mut budget = 4 * MAX_BYTES;
        for _ in 0..count {
            let n = usize::from(file.ushort255()?);
            if !(1..4096).contains(&n) {
                return None;
            }
            records_left = records_left.checked_sub(n)?;
            size += 12 + 16 * n;
            let flavor = file.take(4)?.try_into().ok()?;
            if !matches!(&flavor, b"OTTO" | b"\0\x01\0\0" | b"true") {
                return None;
            }
            let mut indices = Vec::with_capacity(n);
            for _ in 0..n {
                let i = usize::from(file.ushort255()?);
                let t = tables.get(i)?;
                budget = budget.checked_sub(t.size.max(t.stored))?;
                if &t.tag == b"glyf" && &tables.get(i + 1)?.tag != b"loca" {
                    return None;
                }
                indices.push(i);
            }
            indices.sort_unstable_by_key(|&i| tables[i].tag);
            if indices
                .windows(2)
                .any(|w| tables[w[0]].tag == tables[w[1]].tag)
            {
                return None;
            }
            let index = |tag: &[u8; 4]| indices.iter().copied().find(|&i| &tables[i].tag == tag);
            if index(b"glyf").map(|i| i + 1) != index(b"loca") {
                return None;
            }
            faces.push(Face { flavor, indices });
        }
        Some(Self {
            version,
            faces,
            size,
        })
    }

    pub(super) fn rebuild(self, tables: &[(&Table, &[u8])]) -> Option<Vec<u8>> {
        let mut out = vec![0; self.size];
        out[..4].copy_from_slice(b"ttcf");
        put(&mut out, 4, self.version);
        put(&mut out, 8, self.faces.len());
        let mut directory = header_len(self.version, self.faces.len())?;
        let mut offsets = vec![None; tables.len()];
        let mut remaining = 4 * MAX_BYTES;
        for (i, face) in self.faces.iter().enumerate() {
            put(&mut out, 12 + 4 * i, directory);
            let entries: Vec<_> = face.indices.iter().map(|&j| tables[j]).collect();
            let bytes = reconstruct(&face.flavor, &entries)?;
            remaining = remaining.checked_sub(bytes.len())?;
            let n = face.indices.len();
            let end = directory + 12 + 16 * n;
            out[directory..end].copy_from_slice(&bytes[..12 + 16 * n]);
            // Transformed loca data is emitted alongside glyf, regardless
            // of the order of other tags between them in the directory.
            let mut order: Vec<_> = (0..n).collect();
            order.sort_unstable_by_key(|&k| word(&bytes, 12 + 16 * k + 8));
            let mut adjustment = None;
            let mut sum = 0u32;
            for k in order {
                let index = face.indices[k];
                let record = 12 + 16 * k;
                let start = word(&bytes, record + 8);
                let length = word(&bytes, record + 12);
                let is_head = &tables[index].0.tag == b"head";
                let offset = if let Some((offset, previous_length)) = offsets[index] {
                    if previous_length != length {
                        return None;
                    }
                    // A reused transformed table must be identical even
                    // when its sibling face has different metric inputs.
                    if !is_head
                        && out.get(offset..offset + length)? != bytes.get(start..start + length)?
                    {
                        return None;
                    }
                    offset
                } else {
                    let offset = out.len();
                    if length > MAX_BYTES - offset {
                        return None;
                    }
                    out.extend_from_slice(bytes.get(start..start + length)?);
                    out.resize(out.len().next_multiple_of(4), 0);
                    offsets[index] = Some((offset, length));
                    offset
                };
                if is_head {
                    adjustment = Some(offset + 8)
                }
                put(&mut out, directory + record + 8, offset);
                sum = sum.wrapping_add(word(&bytes, record + 4) as u32);
            }
            if let Some(pos) = adjustment {
                sum = sum.wrapping_add(sfnt::checksum(&out[directory..end]));
                put(&mut out, pos, 0xB1B0_AFBAu32.wrapping_sub(sum) as usize);
            }
            directory = end;
        }
        Some(out)
    }
}

// Used only inside directories just written by our own SFNT writer.
fn word(bytes: &[u8], at: usize) -> usize {
    u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}
fn put(out: &mut [u8], at: usize, value: usize) {
    out[at..at + 4].copy_from_slice(&(value as u32).to_be_bytes())
}
