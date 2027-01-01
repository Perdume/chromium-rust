// WOFF2 decoding, translated from Chromium third_party/woff2.
// See upstream/WOFF2-LICENSE. Table semantics are checked later by File::parse.
mod collection;
mod glyph;
use super::{MAX_BYTES, sfnt};
use brotli_decompressor::{BrotliDecompressStream, BrotliResult, BrotliState, StandardAlloc};
use std::collections::BTreeSet;

const TAGS: [&[u8; 4]; 63] = [
    b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post", b"cvt ", b"fpgm",
    b"glyf", b"loca", b"prep", b"CFF ", b"VORG", b"EBDT", b"EBLC", b"gasp", b"hdmx", b"kern",
    b"LTSH", b"PCLT", b"VDMX", b"vhea", b"vmtx", b"BASE", b"GDEF", b"GPOS", b"GSUB", b"EBSC",
    b"JSTF", b"MATH", b"CBDT", b"CBLC", b"COLR", b"CPAL", b"SVG ", b"sbix", b"acnt", b"avar",
    b"bdat", b"bloc", b"bsln", b"cvar", b"fdsc", b"feat", b"fmtx", b"fvar", b"gvar", b"hsty",
    b"just", b"lcar", b"mort", b"morx", b"opbd", b"prop", b"trak", b"Zapf", b"Silf", b"Glat",
    b"Gloc", b"Feat", b"Sill",
];

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (data, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(data)
    }
    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn short(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }
    fn word(&mut self) -> Option<usize> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?) as usize)
    }
    fn base128(&mut self) -> Option<usize> {
        let mut n = 0u32;
        for i in 0..5 {
            let b = self.byte()?;
            if (i == 0 && b == 128) || n > u32::MAX >> 7 {
                return None;
            }
            n = (n << 7) | u32::from(b & 127);
            if b < 128 {
                return Some(n as usize);
            }
        }
        None
    }
    fn ushort255(&mut self) -> Option<u16> {
        Some(match self.byte()? {
            253 => self.short()?,
            254 => 506 + u16::from(self.byte()?),
            255 => 253 + u16::from(self.byte()?),
            n => n.into(),
        })
    }
}

struct Table {
    tag: [u8; 4],
    size: usize,
    stored: usize,
    transformed: bool,
}

impl Table {
    fn read(file: &mut Reader) -> Option<Self> {
        let flags = file.byte()?;
        let tag = if let Some(tag) = TAGS.get(usize::from(flags & 63)) {
            **tag
        } else {
            file.take(4)?.try_into().ok()?
        };
        let version = flags >> 6;
        let transformed = match (&tag, version) {
            (b"glyf" | b"loca", 0) | (b"hmtx", 1) => true,
            (b"glyf" | b"loca", 3) | (_, 0) => false,
            _ => return None,
        };
        let size = file.base128()?;
        let stored = if transformed { file.base128()? } else { size };
        if size > MAX_BYTES || stored > MAX_BYTES || (transformed && &tag == b"loca" && stored != 0)
        {
            return None;
        }
        Some(Self {
            tag,
            size,
            stored,
            transformed,
        })
    }
}

// Use standard Brotli windows and a fixed destination. Require both the
// stream terminator and the exact uncompressed length from the directory.
fn inflate(compressed: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut state = BrotliState::new_strict(
        StandardAlloc::default(),
        StandardAlloc::default(),
        StandardAlloc::default(),
    );
    let mut data = vec![0; size];
    let mut available_in = compressed.len();
    let mut available_out = size;
    let mut written = 0;
    let status = BrotliDecompressStream(
        &mut available_in,
        &mut 0,
        compressed,
        &mut available_out,
        &mut written,
        &mut data,
        &mut 0,
        &mut state,
    );
    (matches!(status, BrotliResult::ResultSuccess) && written == size).then_some(data)
}

fn metrics(data: &[u8], count: usize, xmin: &[i16], size: usize) -> Option<Vec<u8>> {
    let mut r = Reader(data);
    let flags = r.byte()?;
    if !(1..=3).contains(&flags)
        || !(1..=xmin.len()).contains(&count)
        || size != 2 * (xmin.len() + count)
    {
        return None;
    }
    let mut advances = Reader(r.take(2 * count)?);
    let mut out = Vec::with_capacity(size);
    for (i, x) in xmin.iter().enumerate() {
        let omitted = if i < count {
            out.extend_from_slice(advances.take(2)?);
            flags & 1 != 0
        } else {
            flags & 2 != 0
        };
        if omitted {
            out.extend_from_slice(&x.to_be_bytes());
        } else {
            out.extend_from_slice(r.take(2)?);
        }
    }
    Some(out)
}

pub(super) fn decode(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut file = Reader(bytes);
    if bytes.len() > MAX_BYTES || file.take(4)? != b"wOF2" {
        return None;
    }
    let flavor: &[u8; 4] = file.take(4)?.try_into().ok()?;
    let ttc = flavor == b"ttcf";
    if !matches!(flavor, b"ttcf" | b"OTTO" | b"\0\x01\0\0" | b"true") || file.word()? != bytes.len()
    {
        return None;
    }
    let count = file.short()?;
    if count == 0 || (!ttc && count >= 4096) || usize::from(count) > super::collection::MAX_RECORDS
    {
        return None;
    }
    file.take(2)?;
    // As in Blink, validate totalSfntSize without trusting it for allocation.
    if !(bytes.len()..=MAX_BYTES).contains(&file.word()?) {
        return None;
    }
    let compressed_len = file.word()?;
    file.take(4)?;
    let metadata = (file.word()?, file.word()?);
    file.take(4)?;
    let private = (file.word()?, file.word()?);
    let mut size = 0;
    let mut tables = Vec::with_capacity(count.into());
    let mut seen = BTreeSet::new();
    for _ in 0..count {
        let t = Table::read(&mut file)?;
        size += t.stored;
        if (!ttc && !seen.insert(t.tag)) || size > MAX_BYTES {
            return None;
        }
        tables.push(t);
    }
    if size == 0 || size > 100 * bytes.len() {
        return None;
    }
    let collection = if ttc {
        Some(collection::Collection::read(&mut file, &tables)?)
    } else {
        None
    };
    let compressed = file.take(compressed_len)?;
    let end = (bytes.len() - file.0.len()).next_multiple_of(4);
    sfnt::check_tail(bytes, end, [metadata, private])?;
    let raw = inflate(compressed, size)?;
    let mut stream = Reader(&raw);
    let mut entries = Vec::with_capacity(tables.len());
    for t in &tables {
        entries.push((t, stream.take(t.stored)?));
    }
    if let Some(collection) = collection {
        collection.rebuild(&entries)
    } else {
        reconstruct(flavor, &entries)
    }
}

fn reconstruct(flavor: &[u8; 4], tables: &[(&Table, &[u8])]) -> Option<Vec<u8>> {
    let mut out = sfnt::Sfnt::new(flavor, tables.len().try_into().ok()?)?;
    let find = |tag: &[u8; 4]| tables.iter().find(|(t, _)| &t.tag == tag).map(|(t, _)| *t);
    let glyf = find(b"glyf");
    let loca = find(b"loca");
    if glyf.map(|t| t.transformed) != loca.map(|t| t.transformed) {
        return None;
    }
    let mut xmin = Vec::new();
    let mut num_metrics = 0;
    for &(t, data) in tables {
        if &t.tag == b"hhea" {
            num_metrics = Reader(data.get(34..)?).short()?.into();
        }
        if !t.transformed {
            out.push(&t.tag, data)?;
            continue;
        }
        match &t.tag {
            b"glyf" => {
                let glyphs = glyph::reconstruct(data, loca?.size)?;
                out.push(b"glyf", &glyphs.outlines)?;
                out.push(b"loca", &glyphs.locations)?;
                xmin = glyphs.xmin;
            }
            b"loca" => {} // written with glyf
            b"hmtx" => out.push(&t.tag, &metrics(data, num_metrics, &xmin, t.size)?)?,
            _ => return None,
        }
    }
    out.finish()
}

#[cfg(test)]
mod tests;
