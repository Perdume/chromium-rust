// Blink Blob::PopulateBlobData, NormalizeType and ClampSliceOffsets.
// The backing store is private to this document, immutable and shared by slices.
use super::*;
use boa_engine::object::builtins::{JsDataView, JsSharedArrayBuffer, JsTypedArray};
use std::{ops::Range, rc::Rc};

#[derive(Clone)]
pub(crate) struct Data {
    bytes: Rc<Vec<u8>>,
    range: Range<usize>,
    pub kind: String,
}

pub(super) fn normalize_type(mut s: String) -> String {
    if s.len() > 65535 || !s.bytes().all(|c| (0x20..=0x7e).contains(&c)) {
        return String::new();
    }
    s.make_ascii_lowercase();
    s
}

fn offsets(size: usize, start: i64, end: i64) -> Range<usize> {
    let offset = |n: i64| {
        if n < 0 {
            size.saturating_sub(n.unsigned_abs() as usize)
        } else {
            (n as usize).min(size)
        }
    };
    let start = offset(start);
    if start == size {
        return 0..0;
    }
    start..offset(end).max(start)
}

// Hold BufferSources until all Web IDL conversions (including getters in
// the options dictionary) finish. A later callback may change their bytes.
pub(super) enum Part {
    Text(String),
    Blob(Data),
    Buffer(JsArrayBuffer, Range<usize>),
}

// Blink's BufferSource conversion rejects shared backing stores for
// these bindings, even if the view spans zero bytes. None of these IDL
// arguments opts into [AllowResizable]. Check the backing object itself.
fn buffer(value: JsValue) -> JsResult<JsArrayBuffer> {
    let obj = value.as_object().ok_or_else(invalid)?;
    if JsSharedArrayBuffer::from_object(obj.clone()).is_ok() {
        return Err(JsNativeError::typ()
            .with_message("The provided ArrayBufferView value must not be shared.")
            .into());
    }
    let buf = JsArrayBuffer::from_object(obj)?;
    if !buf.borrow().data().is_fixed_len() {
        return Err(JsNativeError::typ()
            .with_message("The provided ArrayBufferView value must not be resizable.")
            .into());
    }
    Ok(buf)
}

impl Part {
    pub fn convert(value: &JsValue, cx: &mut Context) -> JsResult<Self> {
        if let Some(obj) = value.as_object() {
            if let Some(blob) = data(&obj) {
                return Ok(Self::Blob(blob));
            }
            if let Some((buffer, range)) = source(obj, cx)? {
                return Ok(Self::Buffer(buffer, range));
            }
        }
        Ok(Self::Text(value.to_string(cx)?.to_std_string_lossy()))
    }
}

impl Data {
    pub(super) fn owned(bytes: Vec<u8>, kind: String) -> Self {
        Self {
            range: 0..bytes.len(),
            bytes: Rc::new(bytes),
            kind,
        }
    }
    pub(super) fn new(parts: Vec<Part>, kind: String, native: bool) -> JsResult<Self> {
        let mut out = Vec::new();
        for part in parts {
            let guard;
            let normalized;
            let bytes: &[u8] = match &part {
                Part::Text(text) if native && text.contains('\r') => {
                    // On Linux each string part is converted separately to LF.
                    normalized = text.replace("\r\n", "\n").replace('\r', "\n");
                    normalized.as_bytes()
                }
                Part::Text(text) => text.as_bytes(),
                Part::Blob(blob) => blob.bytes(),
                Part::Buffer(buf, range) => {
                    guard = buf.data();
                    guard
                        .as_deref()
                        .and_then(|b| b.get(range.clone()))
                        .unwrap_or_default()
                }
            };
            out.try_reserve(bytes.len())
                .map_err(|_| JsNativeError::range().with_message("Blob allocation failed"))?;
            out.extend_from_slice(bytes);
        }
        Ok(Self {
            range: 0..out.len(),
            bytes: Rc::new(out),
            kind,
        })
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes[self.range.clone()]
    }
    pub fn slice(&self, start: i64, end: i64, kind: String) -> Self {
        let r = offsets(self.range.len(), start, end);
        let base = self.range.start;
        Self {
            bytes: self.bytes.clone(),
            range: base + r.start..base + r.end,
            kind,
        }
    }
}

pub(crate) fn source(
    obj: JsObject,
    cx: &mut Context,
) -> JsResult<Option<(JsArrayBuffer, Range<usize>)>> {
    if let Ok(bytes) = JsArrayBuffer::from_object(obj.clone()) {
        if !bytes.borrow().data().is_fixed_len() {
            return Err(JsNativeError::typ()
                .with_message("The provided ArrayBuffer value must not be resizable.")
                .into());
        }
        let end = bytes.byte_length();
        return Ok(Some((bytes, 0..end)));
    }
    if let Ok(view) = JsTypedArray::from_object(obj.clone()) {
        let buf = buffer(view.buffer(cx)?)?;
        let start = view.byte_offset(cx)?;
        return Ok(Some((buf, start..start + view.byte_length(cx)?)));
    }
    if let Ok(view) = JsDataView::from_object(obj) {
        let buf = buffer(view.buffer(cx)?)?;
        if buf.data().is_none() {
            return Ok(Some((buf, 0..0)));
        }
        let start = view.byte_offset(cx)? as usize;
        return Ok(Some((buf, start..start + view.byte_length(cx)? as usize)));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "run upstream/compare-blob.sh with the verified Chromium sources"]
    fn blink_slice_and_type() {
        use std::io::{BufRead, BufReader};
        let file = std::fs::File::open(std::env::var_os("BLINK_BLOB_VECTORS").unwrap()).unwrap();
        let mut lines = BufReader::new(file).lines().map(Result::unwrap);
        for unit in 0..=u16::MAX {
            let s = normalize_type(String::from_utf16_lossy(&[unit]));
            let expected = lines.next().unwrap().parse::<i32>().unwrap();
            assert_eq!(
                s.bytes().next().map_or(-1, i32::from),
                expected,
                "U+{unit:04X}"
            );
        }
        for size in [65535, 65536] {
            assert_eq!(
                normalize_type("T".repeat(size)).len(),
                lines.next().unwrap().parse::<usize>().unwrap()
            );
        }
        for _ in 0..100_000 {
            let line = lines.next().unwrap();
            let nums: Vec<i64> = line
                .split_whitespace()
                .map(|n| n.parse().unwrap())
                .collect();
            assert_eq!(
                offsets(nums[0] as usize, nums[1], nums[2]),
                nums[3] as usize..nums[4] as usize,
                "{line}"
            );
        }
        assert!(lines.next().is_none());
        eprintln!("Blink matched 100000 slice ranges and 65538 type inputs");
    }
}
