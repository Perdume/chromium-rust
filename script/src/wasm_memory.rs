// V8 src/wasm/wasm-js.cc and wasm-objects.cc. This is the JS Memory
// interface and its storage. It does not compile or execute wasm modules.
use boa_engine::{
    Context, JsArgs, JsBigInt, JsData, JsNativeError, JsResult, JsSymbol, JsValue, NativeFunction,
    class::{Class, ClassBuilder},
    js_string,
    object::{
        FunctionObjectBuilder, IntegrityLevel, ObjectInitializer,
        builtins::{JsArrayBuffer, JsSharedArrayBuffer},
    },
    property::Attribute,
};
use boa_gc::{Finalize, Trace};

const PAGE: usize = 65536;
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
    pages: u64,
    maximum: u64,
    wide: bool,
    storage: Option<JsSharedArrayBuffer>,
    buffer: JsValue,
}

fn private_buffer(len: usize, cx: &mut Context) -> JsResult<JsArrayBuffer> {
    let buffer = JsArrayBuffer::new(len, cx)?;
    buffer.borrow_mut().data_mut().set_detach_key(true.into());
    Ok(buffer)
}

fn shared_buffer(storage: &JsSharedArrayBuffer, len: usize, cx: &mut Context) -> JsResult<JsValue> {
    let prefix = storage.inner().fixed_prefix(len).ok_or_else(range)?;
    let buffer: boa_engine::JsObject = JsSharedArrayBuffer::from_buffer(prefix, cx).into();
    buffer.set_integrity_level(IntegrityLevel::Frozen, cx)?;
    Ok(buffer.into())
}

fn grow(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let object = this.as_object().ok_or_else(invalid)?;
    let wide = object.downcast_ref::<Memory>().ok_or_else(invalid)?.wide;
    // valueOf can itself grow this memory. Take the old size after conversion.
    let delta = address(args.get_or_undefined(0), wide, cx)?;
    let mut memory = object.downcast_mut::<Memory>().ok_or_else(invalid)?;
    let old = memory.pages;
    if delta > memory.maximum - old {
        return Err(range().into());
    }
    let len = (old + delta) as usize * PAGE;
    memory.buffer = if let Some(storage) = &memory.storage {
        // V8 refreshes a shared fixed-length wrapper only on actual growth.
        if delta == 0 {
            memory.buffer.clone()
        } else {
            shared_buffer(storage, len, cx)?
        }
    } else {
        // Allocate first so failure leaves the original buffer intact.
        let next = private_buffer(len, cx)?;
        let current = JsArrayBuffer::from_object(memory.buffer.as_object().ok_or_else(invalid)?)?;
        let bytes = current.detach(&true.into())?;
        next.data_mut().unwrap()[..bytes.len()].copy_from_slice(&bytes);
        next.into()
    };
    memory.pages += delta;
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
        let maximum = maximum.min(LIMIT);
        let len = pages as usize * PAGE;
        let (storage, buffer) = if shared {
            let backing = JsSharedArrayBuffer::new(maximum as usize * PAGE, cx)?;
            let view = shared_buffer(&backing, len, cx)?;
            (Some(backing), view)
        } else {
            (None, private_buffer(len, cx)?.into())
        };
        Ok(Self {
            pages,
            maximum,
            wide,
            storage,
            buffer,
        })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        let get = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|this, _, _| {
                let obj = this.as_object().ok_or_else(invalid)?;
                Ok(obj
                    .downcast_ref::<Memory>()
                    .ok_or_else(invalid)?
                    .buffer
                    .clone())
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
    for line in BufReader::new(file).lines() {
        let line = line.unwrap();
        let (input, result) = line.split_once(' ').unwrap();
        let value = f64::from_bits(input.parse().unwrap());
        let actual = enforce_u32(value).map_or(-1, |v| v as i64);
        assert_eq!(actual, result.parse::<i64>().unwrap(), "{line}");
        count += 1;
    }
    assert_eq!(count, 100027);
    eprintln!("V8 matched {count} numeric WebAssembly memory inputs");
}
