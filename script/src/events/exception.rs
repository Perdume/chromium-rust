// Blink DOMException name table and legacy constants from dom_exception.idl.
use super::*;

// Names and default messages from dom_exception.cc, in IDL constant order.
const LEGACY: [(&str, &str, &str); 25] = [
    (
        "INDEX_SIZE_ERR",
        "IndexSizeError",
        "Index or size was negative, or greater than the allowed value.",
    ),
    ("DOMSTRING_SIZE_ERR", "", ""),
    (
        "HIERARCHY_REQUEST_ERR",
        "HierarchyRequestError",
        "A Node was inserted somewhere it doesn't belong.",
    ),
    (
        "WRONG_DOCUMENT_ERR",
        "WrongDocumentError",
        "A Node was used in a different document than the one that created it (that doesn't support it).",
    ),
    (
        "INVALID_CHARACTER_ERR",
        "InvalidCharacterError",
        "The string contains invalid characters.",
    ),
    ("NO_DATA_ALLOWED_ERR", "", ""),
    (
        "NO_MODIFICATION_ALLOWED_ERR",
        "NoModificationAllowedError",
        "An attempt was made to modify an object where modifications are not allowed.",
    ),
    (
        "NOT_FOUND_ERR",
        "NotFoundError",
        "An attempt was made to reference a Node in a context where it does not exist.",
    ),
    (
        "NOT_SUPPORTED_ERR",
        "NotSupportedError",
        "The implementation did not support the requested type of object or operation.",
    ),
    (
        "INUSE_ATTRIBUTE_ERR",
        "InUseAttributeError",
        "An attempt was made to add an attribute that is already in use elsewhere.",
    ),
    (
        "INVALID_STATE_ERR",
        "InvalidStateError",
        "An attempt was made to use an object that is not, or is no longer, usable.",
    ),
    (
        "SYNTAX_ERR",
        "SyntaxError",
        "An invalid or illegal string was specified.",
    ),
    (
        "INVALID_MODIFICATION_ERR",
        "InvalidModificationError",
        "The object can not be modified in this way.",
    ),
    (
        "NAMESPACE_ERR",
        "NamespaceError",
        "An attempt was made to create or change an object in a way which is incorrect with regard to namespaces.",
    ),
    (
        "INVALID_ACCESS_ERR",
        "InvalidAccessError",
        "A parameter or an operation was not supported by the underlying object.",
    ),
    ("VALIDATION_ERR", "", ""),
    (
        "TYPE_MISMATCH_ERR",
        "TypeMismatchError",
        "The type of an object was incompatible with the expected type of the parameter associated to the object.",
    ),
    (
        "SECURITY_ERR",
        "SecurityError",
        "An attempt was made to break through the security policy of the user agent.",
    ),
    ("NETWORK_ERR", "NetworkError", "A network error occurred."),
    ("ABORT_ERR", "AbortError", "The user aborted a request."),
    (
        "URL_MISMATCH_ERR",
        "URLMismatchError",
        "A worker global scope represented an absolute URL that is not equal to the resulting absolute URL.",
    ),
    (
        "QUOTA_EXCEEDED_ERR",
        "QuotaExceededError",
        "An attempt was made to add something to storage that exceeded the quota.",
    ),
    ("TIMEOUT_ERR", "TimeoutError", "A timeout occurred."),
    (
        "INVALID_NODE_TYPE_ERR",
        "InvalidNodeTypeError",
        "The supplied node is invalid or has an invalid ancestor for this operation.",
    ),
    (
        "DATA_CLONE_ERR",
        "DataCloneError",
        "An object could not be cloned.",
    ),
];

fn lookup(name: &JsString) -> (i32, &'static str) {
    LEGACY
        .iter()
        .enumerate()
        .find(|(_, (_, n, _))| !n.is_empty() && *name == *n)
        .map_or((0, ""), |(i, (_, _, text))| (i as i32 + 1, *text))
}

#[derive(Trace, Finalize, JsData)]
pub(super) struct Exception {
    name: JsString,
    message: JsString,
    code: i32,
}

impl Class for Exception {
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    const NAME: &'static str = "DOMException";

    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let text = |i, cx: &mut Context, default: &str| {
            let value = args.get_or_undefined(i);
            if value.is_undefined() {
                Ok(JsString::from(default))
            } else {
                value.to_string(cx)
            }
        };
        let message = text(0, cx, "")?;
        let name = text(1, cx, "Error")?;
        let (code, _) = lookup(&name);
        Ok(Self {
            name,
            message,
            code,
        })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        for (i, (label, _, _)) in LEGACY.iter().enumerate() {
            let code = i as i32 + 1;
            class
                .static_property(JsString::from(*label), code, Attribute::ENUMERABLE)
                .property(JsString::from(*label), code, Attribute::ENUMERABLE);
        }
        for key in ["code", "name", "message"] {
            let get = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, _| {
                    let obj = this
                        .as_object()
                        .ok_or_else(|| invalid("Illegal invocation"))?;
                    let data = obj
                        .downcast_ref::<Exception>()
                        .ok_or_else(|| invalid("Illegal invocation"))?;
                    Ok(match key {
                        "code" => data.code.into(),
                        "name" => data.name.clone().into(),
                        _ => data.message.clone().into(),
                    })
                }),
            )
            .build();
            class.accessor(JsString::from(key), Some(get), None, ACCESS);
        }
        class.property(
            boa_engine::JsSymbol::to_string_tag(),
            js_string!("DOMException"),
            Attribute::CONFIGURABLE,
        );
        Ok(())
    }
}

pub(super) fn create(name: &'static str, cx: &mut Context) -> JsResult<JsError> {
    with_message(name, None, cx)
}

pub(super) fn with_message(
    name: &'static str,
    message: Option<&str>,
    cx: &mut Context,
) -> JsResult<JsError> {
    let (code, default) = lookup(&JsString::from(name));
    let message = message.unwrap_or(default);
    let data = Exception {
        name: name.into(),
        message: message.into(),
        code,
    };
    // V8ThrowDOMException::AttachStackProperty runs on API throws, not
    // on "new DOMException()". Capture only JS positions and names here.
    let obj = Exception::from_data(data, cx)?;
    let mut stack = format!("{name}: {message}");
    for frame in cx.stack_trace().take(10) {
        use std::fmt::Write;
        let location = frame.position();
        let _ = write!(
            stack,
            "\n    at {}",
            location.function_name.to_std_string_lossy()
        );
        if let Some(pos) = location.position {
            let _ = write!(stack, " ({}:{})", pos.line_number(), pos.column_number());
        }
    }
    obj.define_property_or_throw(
        js_string!("stack"),
        PropertyDescriptor::builder()
            .value(JsString::from(stack))
            .writable(true)
            .configurable(true),
        cx,
    )?;
    Ok(JsError::from_opaque(obj.into()))
}

// V8 builtins-error.cc checks native Error and host error brands, ignoring
// the prototype chain, Symbol.toStringTag and proxies.
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Exception>()?;
    let error = cx.intrinsics().constructors().error();
    cx.get_global_class::<Exception>()
        .unwrap()
        .prototype()
        .set_prototype(Some(error.prototype()));
    let ctor = error.constructor();
    let is_error = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_fn_ptr(|_, args, _| {
            Ok(args
                .get_or_undefined(0)
                .as_object()
                .is_some_and(|o| {
                    o.is::<boa_engine::builtins::error::Error>() || o.is::<Exception>()
                })
                .into())
        }),
    )
    .name(js_string!("isError"))
    .length(1)
    .build();
    ctor.define_property_or_throw(
        js_string!("isError"),
        PropertyDescriptor::builder()
            .value(is_error)
            .writable(true)
            .configurable(true),
        cx,
    )?;
    Ok(())
}
