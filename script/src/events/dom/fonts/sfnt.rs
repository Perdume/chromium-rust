// Shared OpenType writer. WOFF2 writes a reconstructed loca immediately
// after glyf, even when other records sort between them in the directory.
use super::MAX_BYTES;

pub(super) fn checksum(padded: &[u8]) -> u32 {
    padded
        .as_chunks::<4>()
        .0
        .iter()
        .fold(0u32, |sum, b| sum.wrapping_add(u32::from_be_bytes(*b)))
}

pub(super) struct Sfnt {
    out: Vec<u8>,
    next: usize,
    directory_end: usize,
    adjustment: Option<usize>,
}

impl Sfnt {
    pub fn new(flavor: &[u8; 4], count: u16) -> Option<Self> {
        if !(1..4096).contains(&count) {
            return None;
        }
        let exponent = count.ilog2() as u16;
        let range = 16u16 << exponent;
        let directory_end = 12 + 16 * usize::from(count);
        let mut out = Vec::with_capacity(directory_end);
        out.extend_from_slice(flavor);
        for n in [count, range, exponent, 16 * count - range] {
            out.extend_from_slice(&n.to_be_bytes());
        }
        out.resize(directory_end, 0);
        Some(Self {
            out,
            next: 12,
            directory_end,
            adjustment: None,
        })
    }
    pub fn push(&mut self, tag: &[u8; 4], data: &[u8]) -> Option<()> {
        let offset = self.out.len();
        if data.len() > MAX_BYTES - offset || self.next >= self.directory_end {
            return None;
        }
        self.out.extend_from_slice(data);
        if tag == b"head" {
            self.out[offset..].get_mut(8..12)?.fill(0);
            self.adjustment = Some(offset + 8);
        }
        self.out.resize(self.out.len().next_multiple_of(4), 0);
        let sum = checksum(&self.out[offset..]);
        let record = &mut self.out[self.next..self.next + 16];
        record[..4].copy_from_slice(tag);
        record[4..8].copy_from_slice(&sum.to_be_bytes());
        record[8..12].copy_from_slice(&(offset as u32).to_be_bytes());
        record[12..].copy_from_slice(&(data.len() as u32).to_be_bytes());
        self.next += 16;
        Some(())
    }
    pub fn finish(mut self) -> Option<Vec<u8>> {
        if self.next != self.directory_end {
            return None;
        }
        let records = self.out[12..self.directory_end].as_chunks_mut::<16>().0;
        records.sort_unstable();
        if records.windows(2).any(|r| r[0][..4] == r[1][..4]) {
            return None;
        }
        if let Some(pos) = self.adjustment {
            let value = 0xB1B0_AFBAu32.wrapping_sub(checksum(&self.out));
            self.out[pos..pos + 4].copy_from_slice(&value.to_be_bytes());
        }
        Some(self.out)
    }
}

// WOFF 1 and 2 allow metadata followed by private data at aligned offsets.
// Neither optional block is exposed to the shaper.
pub(super) fn check_tail(bytes: &[u8], mut end: usize, blocks: [(usize, usize); 2]) -> Option<()> {
    if end > bytes.len() {
        return None;
    }
    for (offset, length) in blocks {
        if offset != 0 {
            if offset != end || offset >= bytes.len() || length > bytes.len() - offset {
                return None;
            }
            end = (offset + length).next_multiple_of(4);
        }
    }
    (end == bytes.len().next_multiple_of(4)).then_some(())
}
