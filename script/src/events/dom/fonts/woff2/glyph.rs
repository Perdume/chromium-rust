// ReconstructGlyf and TripletDecode from third_party/woff2/src/woff2_dec.cc.
// See upstream/WOFF2-LICENSE.
use super::{MAX_BYTES, Reader};

pub(super) struct Glyphs {
    pub outlines: Vec<u8>,
    pub locations: Vec<u8>,
    pub xmin: Vec<i16>,
}

// WOFF2 encodes point deltas in one to four bytes according to a flag.
// The high bit means off-curve, and the low bits encode signs.
pub(super) fn delta(flag: u8, r: &mut Reader) -> Option<(i32, i32)> {
    let f = i32::from(flag & 127);
    let sign = |s: i32, v: i32| if s & 1 != 0 { v } else { -v };
    let a = i32::from(r.byte()?);
    let (x, y) = match f {
        0..10 => return Some((0, sign(f, ((f & 14) << 7) + a))),
        10..20 => return Some((sign(f, (((f - 10) & 14) << 7) + a), 0)),
        20..84 => (
            1 + ((f - 20) & 48) + (a >> 4),
            1 + (((f - 20) & 12) << 2) + (a & 15),
        ),
        84..120 => (
            1 + ((f - 84) / 12) * 256 + a,
            1 + (((f - 84) % 12) >> 2) * 256 + i32::from(r.byte()?),
        ),
        120..124 => {
            let b = i32::from(r.byte()?);
            ((a << 4) + (b >> 4), ((b & 15) << 8) + i32::from(r.byte()?))
        }
        _ => ((a << 8) + i32::from(r.byte()?), i32::from(r.short()?)),
    };
    Some((sign(f, x), sign(f >> 1, y)))
}

// TrueType uses separate x and y streams. A zero delta consumes no bytes.
fn axis(delta: i32, short: u8, same: u8, stream: &mut Vec<u8>) -> u8 {
    if delta == 0 {
        same
    } else if delta.abs() < 256 {
        stream.push(delta.unsigned_abs() as u8);
        if delta > 0 { short | same } else { short }
    } else {
        stream.extend_from_slice(&(delta as i16).to_be_bytes());
        0
    }
}

#[derive(Default)]
struct Points {
    flags: Vec<u8>,
    xs: Vec<u8>,
    ys: Vec<u8>,
}
impl Points {
    fn decode(&mut self, flags: &[u8], r: &mut Reader, overlap: bool) -> Option<[i16; 4]> {
        self.flags.clear();
        self.xs.clear();
        self.ys.clear();
        let (mut x, mut y) = (0i32, 0i32);
        let mut bounds = [0; 4];
        let mut repeat = 0u8;
        let mut last = None;
        for (i, &flag) in flags.iter().enumerate() {
            let (dx, dy) = delta(flag, r)?;
            x = x.checked_add(dx)?;
            y = y.checked_add(dy)?;
            if i == 0 {
                bounds = [x, y, x, y];
            } else {
                bounds[0] = bounds[0].min(x);
                bounds[1] = bounds[1].min(y);
                bounds[2] = bounds[2].max(x);
                bounds[3] = bounds[3].max(y);
            }
            let mut f = u8::from(flag & 128 == 0);
            if i == 0 && overlap {
                f |= 64;
            }
            f |= axis(dx, 2, 16, &mut self.xs);
            f |= axis(dy, 4, 32, &mut self.ys);
            if last == Some(f) && repeat < 255 {
                *self.flags.last_mut()? |= 8;
                repeat += 1;
            } else {
                if repeat != 0 {
                    self.flags.push(repeat);
                }
                self.flags.push(f);
                repeat = 0;
                last = Some(f);
            }
        }
        if repeat != 0 {
            self.flags.push(repeat);
        }
        Some(bounds.map(|v| v as i16))
    }
    fn write(&self, dst: &mut Vec<u8>) {
        dst.extend_from_slice(&self.flags);
        dst.extend_from_slice(&self.xs);
        dst.extend_from_slice(&self.ys);
    }
}

fn components(r: &mut Reader, dst: &mut Vec<u8>) -> Option<bool> {
    let mut instructions = false;
    loop {
        let flags = r.short()?;
        instructions |= flags & 256 != 0;
        let args = if flags & 1 == 0 { 2 } else { 4 };
        let matrix = if flags & 8 != 0 {
            2
        } else if flags & 64 != 0 {
            4
        } else if flags & 128 != 0 {
            8
        } else {
            0
        };
        dst.extend_from_slice(&flags.to_be_bytes());
        dst.extend_from_slice(r.take(2 + args + matrix)?);
        if flags & 32 == 0 {
            return Some(instructions);
        }
    }
}

fn hints(data: &mut Reader, instructions: &mut Reader, dst: &mut Vec<u8>) -> Option<()> {
    let size = data.ushort255()?;
    dst.extend_from_slice(&size.to_be_bytes());
    dst.extend_from_slice(instructions.take(usize::from(size))?);
    Some(())
}

fn bit(bitmap: &[u8], index: usize) -> bool {
    bitmap[index / 8] & (128 >> (index % 8)) != 0
}

pub(super) fn reconstruct(data: &[u8], loca_size: usize) -> Option<Glyphs> {
    let mut r = Reader(data);
    let version = r.short()?;
    let flags = r.short()?;
    let count = usize::from(r.short()?);
    let index = r.short()?;
    if version != 0
        || flags > 1
        || index > 1
        || loca_size != (count + 1) * if index == 0 { 2 } else { 4 }
    {
        return None;
    }
    let mut lengths = [0; 7];
    for len in &mut lengths {
        *len = r.word()?;
    }
    let mut streams = [&[][..]; 7];
    for (stream, size) in streams.iter_mut().zip(lengths) {
        *stream = r.take(size)?;
    }
    let [
        mut contours,
        mut sizes,
        mut flags_stream,
        mut points_stream,
        mut composite,
        mut boxes,
        mut instructions,
    ] = streams.map(Reader);
    let overlap = if flags & 1 != 0 {
        Some(r.take(count.div_ceil(8))?)
    } else {
        None
    };
    let bbox = boxes.take(count.div_ceil(32) * 4)?;
    let mut locations = Vec::with_capacity(loca_size);
    let mut xmin = Vec::with_capacity(count);
    let mut outlines = Vec::new();
    let mut points = Points::default();
    for i in 0..=count {
        // loca has one more entry than the glyph count.
        let start = outlines.len();
        if index == 0 {
            locations.extend_from_slice(&u16::try_from(start / 2).ok()?.to_be_bytes());
        } else {
            locations.extend_from_slice(&(start as u32).to_be_bytes());
        }
        if i == count {
            break;
        }
        let n = contours.short()?;
        let explicit = bit(bbox, i);
        if n == 0 {
            if explicit {
                return None;
            }
            xmin.push(0);
            continue;
        }
        outlines.extend_from_slice(&n.to_be_bytes());
        if explicit {
            outlines.extend_from_slice(boxes.take(8)?);
        } else if n == u16::MAX {
            return None; // composite glyphs must supply a bounding box
        } else {
            outlines.resize(start + 10, 0);
        }
        if n == u16::MAX {
            if components(&mut composite, &mut outlines)? {
                hints(&mut points_stream, &mut instructions, &mut outlines)?;
            }
        } else {
            let mut total = 0usize;
            for _ in 0..n {
                total += usize::from(sizes.ushort255()?);
                let end = u16::try_from(total.checked_sub(1)?).ok()?;
                outlines.extend_from_slice(&end.to_be_bytes());
            }
            let bounds = points.decode(
                flags_stream.take(total)?,
                &mut points_stream,
                overlap.is_some_and(|map| bit(map, i)),
            )?;
            if !explicit {
                for (pair, v) in outlines[start + 2..start + 10]
                    .as_chunks_mut::<2>()
                    .0
                    .iter_mut()
                    .zip(bounds)
                {
                    *pair = v.to_be_bytes();
                }
            }
            hints(&mut points_stream, &mut instructions, &mut outlines)?;
            points.write(&mut outlines);
        }
        xmin.push(i16::from_be_bytes([
            outlines[start + 2],
            outlines[start + 3],
        ]));
        if outlines.len() > MAX_BYTES {
            return None;
        }
        outlines.resize(outlines.len().next_multiple_of(4), 0);
    }
    Some(Glyphs {
        outlines,
        locations,
        xmin,
    })
}
