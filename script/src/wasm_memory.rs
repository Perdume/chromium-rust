// V8 src/wasm/wasm-js.cc and wasm-objects.cc. This is the JS Memory
// interface and its storage. It does not compile or execute wasm modules.
use boa_engine::{
    Context, JsArgs, JsBigInt, JsData, JsNativeError, JsResult, JsSymbol, JsValue, NativeFunction,
    builtins::array_buffer::{SharedArrayBuffer, WASM_PAGE_SIZE},
    class::{Class, ClassBuilder},
    js_string,
    object::{
        FunctionObjectBuilder, IntegrityLevel, ObjectInitializer,
        builtins::{JsArrayBuffer, JsSharedArrayBuffer},
    },
    property::Attribute,
};
use boa_gc::{Finalize, Trace};

const PAGE: usize = WASM_PAGE_SIZE as usize;
// The isolated worker has a 512 MiB address space limit. A shared allocation
// must keep its address stable across growth, including for old buffer views.
const LIMIT: u64 = 1024;
const FLAGS: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);

fn invalid() -> JsNativeError {
    JsNativeError::typ().with_message("Invalid WebAssembly.Memory argument or receiver")
}
fn range() -> JsNativeError {
    JsNativeError::range().with_message("WebAssembly.Memory size exceeds the allowed range")
}

fn address(v: &JsValue, wide: bool, cx: &mut Context) -> JsResult<u64> {
    if wide {
        return u64::try_from(v.to_bigint(cx)?.as_inner()).map_err(|_| invalid().into());
    }
    enforce_u32(v.to_number(cx)?)
}

fn enforce_u32(n: f64) -> JsResult<u64> {
    if !(0.0..=f64::from(u32::MAX)).contains(&n) {
        return Err(invalid().into());
    }
    Ok(n as u64)
}

#[derive(Trace, Finalize, JsData)]
struct Memory {
    maximum: Option<u64>,
    wide: bool,
    resizable: bool,
    // Private buffers own their bytes. For shared memory the authoritative
    // length lives on the backing store, even after switching JS wrappers.
    storage: Option<JsSharedArrayBuffer>,
    buffer: JsValue,
}

fn private_buffer(len: usize, maximum: Option<u64>, cx: &mut Context) -> JsResult<JsArrayBuffer> {
    let buffer = JsArrayBuffer::new(len, cx)?;
    buffer
        .borrow_mut()
        .data_mut()
        .bind_wasm_memory(maximum, LIMIT * WASM_PAGE_SIZE);
    Ok(buffer)
}

fn shared_buffer(
    storage: &JsSharedArrayBuffer,
    resizable: bool,
    cx: &mut Context,
) -> JsResult<JsValue> {
    let backing = storage.inner();
    let view = if resizable {
        backing
    } else {
        backing
            .fixed_prefix(storage.byte_length())
            .ok_or_else(range)?
    };
    let buffer: boa_engine::JsObject = JsSharedArrayBuffer::from_buffer(view, cx).into();
    buffer.set_integrity_level(IntegrityLevel::Frozen, cx)?;
    Ok(buffer.into())
}

impl Memory {
    fn private(&self) -> JsResult<JsArrayBuffer> {
        JsArrayBuffer::from_object(self.buffer.as_object().ok_or_else(invalid)?)
    }

    fn pages(&self) -> JsResult<u64> {
        let len = match &self.storage {
            Some(storage) => storage.byte_length(),
            None => self.private()?.byte_length(),
        };
        Ok((len / PAGE) as u64)
    }

    // An older growable shared wrapper can extend the allocation while
    // memory.buffer is fixed. Refresh only the cache, never the old view.
    fn current(&mut self, cx: &mut Context) -> JsResult<JsValue> {
        if let Some(storage) = &self.storage
            && !self.resizable
        {
            let cached =
                JsSharedArrayBuffer::from_object(self.buffer.as_object().ok_or_else(invalid)?)?;
            if cached.byte_length() != storage.byte_length() {
                self.buffer = shared_buffer(storage, false, cx)?;
            }
        }
        Ok(self.buffer.clone())
    }

    fn change(&mut self, resizable: bool, cx: &mut Context) -> JsResult<JsValue> {
        if self.resizable == resizable {
            return self.current(cx);
        }
        let maximum = if resizable {
            Some(
                self.maximum.ok_or_else(|| {
                    JsNativeError::typ().with_message("Memory must have a maximum")
                })? * WASM_PAGE_SIZE,
            )
        } else {
            None
        };
        self.buffer = match &self.storage {
            Some(storage) => shared_buffer(storage, resizable, cx)?,
            None => {
                // Move the existing block without copying or changing its size.
                let current = self.private()?;
                let bytes = current.detach(&true.into())?;
                let next = JsArrayBuffer::from_byte_block(bytes, cx)?;
                next.borrow_mut()
                    .data_mut()
                    .bind_wasm_memory(maximum, LIMIT * WASM_PAGE_SIZE);
                next.into()
            }
        };
        self.resizable = resizable;
        Ok(self.buffer.clone())
    }

    fn extend(&mut self, delta: u64, cx: &mut Context) -> JsResult<u64> {
        let old = self.pages()?;
        if delta > self.maximum.unwrap_or(LIMIT).min(LIMIT) - old {
            return Err(range().into());
        }
        let len = (old + delta) * WASM_PAGE_SIZE;
        if let Some(storage) = &self.storage {
            storage.inner().grow_to(len)?;
        } else if self.resizable {
            self.private()?.borrow_mut().data_mut().resize(len)?;
        } else {
            // A fixed private buffer detaches even on grow(0). Allocate
            // first so a failed growth leaves the previous buffer usable.
            let next = private_buffer(len as usize, None, cx)?;
            let bytes = self.private()?.detach(&true.into())?;
            next.data_mut().unwrap()[..bytes.len()].copy_from_slice(&bytes);
            self.buffer = next.into();
        }
        Ok(old)
    }
}

fn convert<const RESIZABLE: bool>(
    this: &JsValue,
    _: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    let object = this.as_object().ok_or_else(invalid)?;
    object
        .downcast_mut::<Memory>()
        .ok_or_else(invalid)?
        .change(RESIZABLE, cx)
}

fn grow(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let object = this.as_object().ok_or_else(invalid)?;
    let wide = object.downcast_ref::<Memory>().ok_or_else(invalid)?.wide;
    // valueOf can itself grow this memory. Take the old size after conversion.
    let delta = address(args.get_or_undefined(0), wide, cx)?;
    let mut memory = object.downcast_mut::<Memory>().ok_or_else(invalid)?;
    let old = memory.extend(delta, cx)?;
    Ok(if wide {
        JsBigInt::from(old).into()
    } else {
        (old as u32).into()
    })
}

impl Class for Memory {
    const NAME: &'static str = "Memory";
    const LENGTH: usize = 1;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let desc = args.get_or_undefined(0).as_object().ok_or_else(invalid)?;
        let kind = desc.get(js_string!("address"), cx)?;
        let wide = if kind.is_undefined() {
            false
        } else {
            match kind.to_string(cx)?.to_std_string_lossy().as_str() {
                "i32" => false,
                "i64" => true,
                _ => return Err(invalid().into()),
            }
        };
        let spec_max = if wide { 262144 } else { 65536 };
        let initial = desc.get(js_string!("initial"), cx)?;
        if initial.is_undefined() {
            return Err(JsNativeError::typ()
                .with_message("WebAssembly.Memory(): Property 'initial' is required")
                .into());
        }
        let pages = address(&initial, wide, cx)?;
        if pages > spec_max {
            return Err(range().into());
        }
        let max = desc.get(js_string!("maximum"), cx)?;
        let maximum = if max.is_undefined() {
            spec_max
        } else {
            address(&max, wide, cx)?
        };
        if !(pages..=spec_max).contains(&maximum) {
            return Err(range().into());
        }
        let shared = desc.get(js_string!("shared"), cx)?.to_boolean();
        if shared && max.is_undefined() {
            return Err(invalid().into());
        }
        if pages > LIMIT {
            return Err(range().into());
        }
        let len = pages as usize * PAGE;
        let (storage, buffer) = if shared {
            let allocation = SharedArrayBuffer::wasm_memory(
                len,
                maximum * WASM_PAGE_SIZE,
                maximum.min(LIMIT) * WASM_PAGE_SIZE,
                cx,
            )?;
            let backing = JsSharedArrayBuffer::from_buffer(allocation, cx);
            let view = shared_buffer(&backing, false, cx)?;
            (Some(backing), view)
        } else {
            (None, private_buffer(len, None, cx)?.into())
        };
        Ok(Self {
            maximum: (!max.is_undefined()).then_some(maximum),
            wide,
            resizable: false,
            storage,
            buffer,
        })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        let get = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|this, _, cx| {
                let obj = this.as_object().ok_or_else(invalid)?;
                obj.downcast_mut::<Memory>()
                    .ok_or_else(invalid)?
                    .current(cx)
            }),
        )
        .name(js_string!("get buffer"))
        .build();
        class
            .property(
                JsSymbol::to_string_tag(),
                js_string!("WebAssembly.Memory"),
                Attribute::CONFIGURABLE,
            )
            .accessor(
                js_string!("buffer"),
                Some(get),
                None,
                Attribute::CONFIGURABLE,
            )
            .method(
                js_string!("toResizableBuffer"),
                0,
                NativeFunction::from_fn_ptr(convert::<true>),
            )
            .method(
                js_string!("toFixedLengthBuffer"),
                0,
                NativeFunction::from_fn_ptr(convert::<false>),
            )
            .method(js_string!("grow"), 1, NativeFunction::from_fn_ptr(grow));
        Ok(())
    }
}

pub fn install(cx: &mut Context) -> JsResult<()> {
    let mut builder = ClassBuilder::new::<Memory>(cx);
    Memory::init(&mut builder)?;
    let ctor = builder.build().constructor();
    let namespace = ObjectInitializer::new(cx)
        .property(
            JsSymbol::to_string_tag(),
            js_string!("WebAssembly"),
            Attribute::CONFIGURABLE,
        )
        .property(js_string!("Memory"), ctor, FLAGS)
        .build();
    cx.register_global_property(js_string!("WebAssembly"), namespace, FLAGS)
}

#[test]
#[ignore = "run upstream/compare-memory.sh with the verified V8 source"]
fn v8_page_conversion() {
    use std::io::{BufRead, BufReader};
    let file = std::fs::File::open(std::env::var_os("V8_MEMORY_INPUT").unwrap()).unwrap();
    let mut count = 0;
    let mut lines = BufReader::new(file).lines();
    for line in lines.by_ref().take(100027) {
        let line = line.unwrap();
        let (input, result) = line.split_once(' ').unwrap();
        let value = f64::from_bits(input.parse().unwrap());
        let actual = enforce_u32(value).map_or(-1, |v| v as i64);
        assert_eq!(actual, result.parse::<i64>().unwrap(), "{line}");
        count += 1;
    }
    assert_eq!(count, 100027);
    let cx = &mut Context::default();
    let mut checks = 0;
    for line in lines {
        let line = line.unwrap();
        let fields: Vec<u64> = line
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect();
        let [old, max, new, ok] = fields[..] else {
            panic!("{line}")
        };
        let buffer = private_buffer(old as usize, Some(max), cx).unwrap();
        assert_eq!(
            buffer.borrow_mut().data_mut().resize(new).is_ok(),
            ok == 1,
            "{line}"
        );
        let shared = SharedArrayBuffer::wasm_memory(old as usize, max, max, cx).unwrap();
        assert_eq!(shared.grow_to(new).is_ok(), ok == 1, "{line}");
        let expected = if ok == 1 { new } else { old } as usize;
        assert_eq!(buffer.byte_length(), expected);
        assert_eq!(
            JsSharedArrayBuffer::from_buffer(shared, cx).byte_length(),
            expected
        );
        checks += 1;
        if checks % 16 == 0 {
            boa_gc::force_collect();
        }
    }
    assert_eq!(checks, 795);
    eprintln!(
        "V8 matched {count} numeric WebAssembly memory inputs and {checks} private and shared resize decisions"
    );
}
