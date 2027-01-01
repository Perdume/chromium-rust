// ReadableByteStreamController, ReadableStreamBYOBRequest.
// Queue entries retain the whole transferred buffer and its visible subrange.
use super::*;
use boa_engine::object::builtins::{JsDataView, JsTypedArray};
pub(super) fn unsigned(value: &JsValue, cx: &mut Context) -> JsResult<usize> {
    let n = value.to_number(cx)?.trunc();
    if !(0.0..=9007199254740991.).contains(&n) {
        return Err(bad().into());
    }
    Ok(n as usize)
}
fn transfer(buf: &JsArrayBuffer, cx: &mut Context) -> JsResult<JsArrayBuffer> {
    JsArrayBuffer::from_byte_block(buf.detach(&undefined())?, cx)
}
fn uint8(cx: &Context) -> JsObject {
    cx.intrinsics()
        .constructors()
        .typed_uint8_array()
        .constructor()
}
fn view(
    ctor: &JsObject,
    buf: &JsArrayBuffer,
    start: usize,
    count: usize,
    cx: &mut Context,
) -> JsResult<JsValue> {
    Ok(ctor
        .construct(&[buf.clone().into(), start.into(), count.into()], None, cx)?
        .into())
}
#[derive(Trace, Finalize)]
pub(super) struct View {
    pub(super) buf: JsArrayBuffer,
    pub(super) start: usize,
    pub(super) len: usize,
}
impl View {
    pub(super) fn parse(value: &JsValue, cx: &mut Context) -> JsResult<Self> {
        let obj = value.as_object().ok_or_else(bad)?;
        if JsArrayBuffer::from_object(obj.clone()).is_ok() {
            return Err(bad().into());
        }
        let (buf, r) = data::source(obj, cx)?.ok_or_else(bad)?;
        if buf.data().is_none() {
            return Err(bad().into());
        }
        Ok(Self {
            buf,
            start: r.start,
            len: r.len(),
        })
    }
}

#[derive(Trace, Finalize)]
pub(super) struct IntoBuffer {
    buf: JsArrayBuffer,
    capacity: usize,
    offset: usize,
    len: usize,
    filled: usize,
    min: usize,
    unit: usize,
    ctor: JsObject,
    pub(super) byob: bool,
}
impl IntoBuffer {
    pub(super) fn read(
        value: &JsValue,
        min: usize,
        detach: bool,
        cx: &mut Context,
    ) -> JsResult<Self> {
        let source = View::parse(value, cx)?;
        if source.len == 0 || min == 0 {
            return Err(bad().into());
        }
        let obj = value.as_object().unwrap();
        let (ctor, count) = if let Ok(ta) = JsTypedArray::from_object(obj.clone()) {
            (
                typed_constructor(ta.kind().ok_or_else(bad)?, cx),
                ta.length(cx)?,
            )
        } else {
            JsDataView::from_object(obj)?;
            (
                cx.intrinsics().constructors().data_view().constructor(),
                source.len,
            )
        };
        if min > count {
            return Err(range().into());
        }
        let unit = source.len / count;
        let capacity = source.buf.byte_length();
        let buf = if detach {
            transfer(&source.buf, cx)?
        } else {
            source.buf.clone()
        };
        Ok(Self {
            buf,
            capacity,
            offset: source.start,
            len: source.len,
            filled: 0,
            min: min * unit,
            unit,
            ctor,
            byob: true,
        })
    }
    pub(super) fn auto(len: usize, cx: &mut Context) -> JsResult<Self> {
        // Limit one automatic allocation in the isolated script worker.
        if len > 64 * 1024 * 1024 {
            return Err(range().into());
        }
        Ok(Self {
            buf: JsArrayBuffer::new(len, cx)?,
            capacity: len,
            offset: 0,
            len,
            filled: 0,
            min: 1,
            unit: 1,
            ctor: uint8(cx),
            byob: false,
        })
    }
    pub(super) fn output(&self, cx: &mut Context) -> JsResult<JsValue> {
        view(
            &self.ctor,
            &self.buf,
            self.offset,
            self.filled / self.unit,
            cx,
        )
    }
    fn remainder(&self, start: usize, cx: &mut Context) -> JsResult<View> {
        let bytes = self.buf.data().ok_or_else(bad)?;
        let raw = bytes
            .get(self.offset + start..self.offset + self.filled)
            .ok_or_else(bad)?;
        Ok(View {
            buf: array_buffer(raw, cx)?,
            start: 0,
            len: raw.len(),
        })
    }
    // FillPullIntoDescriptorFromQueue consumes only whole elements once
    // minimumFill is reached. Earlier reads may retain partial elements.
    fn fill(&mut self, queue: &mut VecDeque<View>, total: &mut f64) -> JsResult<bool> {
        let (end, ready) = fill_limit(*total as usize, self.len, self.filled, self.min, self.unit);
        while self.filled < end {
            let src = queue.front_mut().ok_or_else(bad)?;
            let n = src.len.min(end - self.filled);
            let start = self.offset + self.filled;
            self.buf
                .data_mut()
                .ok_or_else(bad)?
                .get_mut(start..start + n)
                .ok_or_else(bad)?
                .copy_from_slice(
                    src.buf
                        .data()
                        .ok_or_else(bad)?
                        .get(src.start..src.start + n)
                        .ok_or_else(bad)?,
                );
            self.filled += n;
            *total -= n as f64;
            src.len -= n;
            src.start += n;
            if src.len == 0 {
                queue.pop_front();
            }
        }
        Ok(ready)
    }
}

pub(super) fn complete(
    pending: VecDeque<Pending>,
    cancelled: bool,
    cx: &mut Context,
) -> JsResult<()> {
    for read in pending {
        if let Some(result) = &read.result {
            let value = match &read.into {
                Some(dest) if dest.byob && !cancelled => dest.output(cx)?,
                _ => undefined(),
            };
            done(result, value, true, cx)?;
        }
    }
    Ok(())
}
pub(super) fn drain(s: &Shared, cx: &mut Context) -> JsResult<()> {
    // Resolve only after all descriptors have been filled. Accessing an
    // inherited then property on the result can synchronously re-enter JS.
    let mut ready = Vec::new();
    loop {
        let (read, value) = {
            let mut st = s.borrow_mut();
            if !st.readable() || st.buffers.is_empty() || st.pending.is_empty() {
                break;
            }
            let mut read = st.pending.pop_front().unwrap();
            let value = if let Some(dest) = read.into.as_mut()
                && dest.byob
            {
                let State { buffers, total, .. } = &mut *st;
                if !dest.fill(buffers, total)? {
                    st.pending.push_front(read);
                    break;
                }
                dest.output(cx)?
            } else {
                let entry = st.buffers.pop_front().unwrap();
                st.total -= entry.len as f64;
                view(&uint8(cx), &entry.buf, entry.start, entry.len, cx)?
            };
            (read, value)
        };
        ready.push((read, value));
    }
    for (read, value) in ready {
        if let Some(result) = &read.result {
            done(result, value, false, cx)?;
        }
    }
    let end = {
        let st = s.borrow();
        st.closing && st.buffers.is_empty() && st.readable()
    };
    if end {
        let invalid = s
            .borrow()
            .pending
            .front()
            .and_then(|p| p.into.as_ref())
            .is_some_and(|d| d.filled % d.unit != 0);
        if invalid {
            let err = JsError::from(bad()).into_opaque(cx)?;
            fail(s, err.clone(), cx)?;
            return Err(JsError::from_opaque(err));
        }
        close(s, false, cx)?;
    }
    Ok(())
}

pub(super) fn enqueue(s: &Shared, value: JsValue, cx: &mut Context) -> JsResult<()> {
    let mut entry = View::parse(&value, cx)?;
    if entry.len == 0 {
        return Err(bad().into());
    }
    entry.buf = transfer(&entry.buf, cx)?;
    {
        let mut st = s.borrow_mut();
        if let Some(first) = st.pending.front_mut()
            && let Some(dest) = first.into.as_mut()
        {
            dest.buf = transfer(&dest.buf, cx)?;
            if first.result.is_none() {
                let extra = dest.remainder(0, cx)?;
                if extra.len > 0 {
                    st.total += extra.len as f64;
                    st.buffers.push_back(extra);
                }
                st.pending.pop_front();
            }
            st.request = None;
        }
        st.total += entry.len as f64;
        st.buffers.push_back(entry);
    }
    drain(s, cx)?;
    pull(s, cx)
}

#[derive(Trace, Finalize, JsData)]
pub(super) struct Request {
    stream: Shared,
    view: JsValue,
}
pub(super) fn request(s: &Shared, cx: &mut Context) -> JsResult<JsValue> {
    let value = {
        let st = s.borrow();
        if let Some(obj) = &st.request {
            return Ok(obj.clone().into());
        }
        let Some(dest) = st.pending.front().and_then(|p| p.into.as_ref()) else {
            return Ok(JsValue::null());
        };
        view(
            &uint8(cx),
            &dest.buf,
            dest.offset + dest.filled,
            dest.len - dest.filled,
            cx,
        )?
    };
    let obj = Request::from_data(
        Request {
            stream: s.clone(),
            view: value,
        },
        cx,
    )?;
    s.borrow_mut().request = Some(obj.clone());
    Ok(obj.into())
}

fn active(this: &JsValue) -> JsResult<Option<(Shared, JsValue)>> {
    let obj = this.as_object().ok_or_else(bad)?;
    let request = obj.downcast_ref::<Request>().ok_or_else(bad)?;
    if request.stream.borrow().request.as_ref() != Some(&obj) {
        return Ok(None);
    }
    Ok(Some((request.stream.clone(), request.view.clone())))
}

fn respond(s: &Shared, n: usize, replace: Option<View>, cx: &mut Context) -> JsResult<()> {
    let (closed, read) = {
        let mut st = s.borrow_mut();
        let closed = st.closed;
        let first = st.pending.front_mut().ok_or_else(bad)?;
        let dest = first.into.as_mut().ok_or_else(bad)?;
        if closed != (n == 0) {
            return Err(bad().into());
        }
        if n > dest.len - dest.filled {
            return Err(range().into());
        }
        dest.buf = if let Some(new) = replace {
            if new.start != dest.offset + dest.filled || new.buf.byte_length() != dest.capacity {
                return Err(range().into());
            }
            transfer(&new.buf, cx)?
        } else {
            transfer(&dest.buf, cx)?
        };
        dest.filled += n;
        let read = if !closed && (first.result.is_none() || dest.filled >= dest.min) {
            let leftover = if first.result.is_none() {
                dest.filled
            } else {
                dest.filled % dest.unit
            };
            if leftover != 0 {
                let extra = if first.result.is_none() {
                    View {
                        buf: dest.buf.clone(),
                        start: dest.offset,
                        len: leftover,
                    }
                } else {
                    dest.remainder(dest.filled - leftover, cx)?
                };
                dest.filled -= leftover;
                st.total += leftover as f64;
                st.buffers.push_front(extra);
            }
            st.pending.pop_front()
        } else {
            None
        };
        st.request = None;
        (closed, read)
    };
    if closed {
        let pending = std::mem::take(&mut s.borrow_mut().pending);
        return complete(pending, false, cx);
    }
    if let Some(read) = read
        && let Some(result) = &read.result
    {
        done(result, read.into.as_ref().unwrap().output(cx)?, false, cx)?;
    }
    drain(s, cx)?;
    pull(s, cx)
}

impl Class for Request {
    const NAME: &'static str = "ReadableStreamBYOBRequest";
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(bad().into())
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag(class, Self::NAME);
        get(
            class,
            "view",
            NativeFunction::from_copy_closure(|this, _, _| {
                Ok(active(this)?.map_or_else(JsValue::null, |(_, v)| v))
            }),
        );
        class.method(
            js_string!("respond"),
            1,
            NativeFunction::from_copy_closure(|this, args, cx| {
                let n = unsigned(args.get_or_undefined(0), cx)?;
                let (s, old) = active(this)?.ok_or_else(bad)?;
                View::parse(&old, cx)?;
                respond(&s, n, None, cx)?;
                Ok(undefined())
            }),
        );
        class.method(
            js_string!("respondWithNewView"),
            1,
            NativeFunction::from_copy_closure(|this, args, cx| {
                let new = View::parse(args.get_or_undefined(0), cx)?;
                let (s, _) = active(this)?.ok_or_else(bad)?;
                respond(&s, new.len, Some(new), cx)?;
                Ok(undefined())
            }),
        );
        Ok(())
    }
}

pub(super) fn fill_limit(
    available: usize,
    len: usize,
    filled: usize,
    min: usize,
    unit: usize,
) -> (usize, bool) {
    let max = filled + (len - filled).min(available);
    let aligned = max - max % unit;
    let ready = aligned >= min;
    (if ready { aligned } else { max }, ready)
}

// A branch keeps its original view for the returned chunk. Give the upstream
// byte source an independent copy of the remaining writable region.
pub(super) fn tee_view(branch: &Shared, cx: &mut Context) -> JsResult<Option<JsValue>> {
    let st = branch.borrow();
    let Some(dest) = st.pending.front().and_then(|r| r.into.as_ref()) else {
        return Ok(None);
    };
    let copy = array_buffer(&dest.buf.data().ok_or_else(bad)?, cx)?;
    Ok(Some(view(
        &uint8(cx),
        &copy,
        dest.offset + dest.filled,
        dest.len - dest.filled,
        cx,
    )?))
}
