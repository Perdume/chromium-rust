// FormData::EncodeMultiPartFormData and FormDataEncoder. No File path is opened.
use super::*;
use std::io::Write;

fn bad_form() -> JsNativeError {
    JsNativeError::typ().with_message("Invalid form body or MIME type")
}
fn crlf(s: &str) -> String {
    s.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n")
}
fn quote(s: &str) -> String {
    s.replace('\r', "%0D")
        .replace('\n', "%0A")
        .replace('"', "%22")
}

pub(crate) fn encode_body(obj: &JsObject) -> JsResult<Option<(Vec<u8>, String)>> {
    if let Some(params) = obj.downcast_ref::<Params>() {
        return Ok(Some((
            query(&params.entries).into_bytes(),
            "application/x-www-form-urlencoded;charset=UTF-8".into(),
        )));
    }
    let Some(fields) = obj.downcast_ref::<List<true>>() else {
        return Ok(None);
    };
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|_| bad_form())?;
    let mut boundary = String::from("----WebKitFormBoundary");
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789AB";
    for b in random {
        boundary.push(char::from(alphabet[usize::from(b & 63)]));
    }
    let mut bytes = Vec::new();
    for (key, entry) in &fields.entries {
        write!(
            bytes,
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"",
            quote(&crlf(key))
        )
        .unwrap();
        match entry {
            Entry::Text(text) => write!(bytes, "\r\n\r\n{}\r\n", crlf(text)).unwrap(),
            Entry::File(obj) => {
                let (name, data) = crate::blob::file_parts(obj);
                let kind = if data.kind.is_empty() {
                    "application/octet-stream"
                } else {
                    &data.kind
                };
                write!(
                    bytes,
                    "; filename=\"{}\"\r\nContent-Type: {kind}\r\n\r\n",
                    quote(&name)
                )
                .unwrap();
                bytes.extend_from_slice(data.bytes());
                bytes.extend_from_slice(b"\r\n");
            }
        }
    }
    write!(bytes, "--{boundary}--\r\n").unwrap();
    Ok(Some((
        bytes,
        format!("multipart/form-data; boundary={boundary}"),
    )))
}

fn parameter<'a>(s: &'a str, wanted: &str) -> Option<&'a str> {
    let mut rest = s.split_once(';')?.1;
    loop {
        let (name, value) = rest.split_once('=')?;
        let value = value.trim_start();
        let (part, tail) = if let Some(quoted) = value.strip_prefix('"') {
            let (part, tail) = quoted.split_once('"')?;
            (part, tail.trim_start())
        } else {
            let end = value.find(';').unwrap_or(value.len());
            (value[..end].trim_end(), &value[end..])
        };
        if name.trim().eq_ignore_ascii_case(wanted) {
            return Some(part);
        }
        rest = tail.strip_prefix(';')?;
    }
}

fn multipart(mime: &str, bytes: &[u8], cx: &mut Context) -> JsResult<Entries> {
    let delimiter = parameter(mime, "boundary")
        .filter(|s| !s.is_empty() && s.len() <= 70 && !s.contains(['\r', '\n']))
        .ok_or_else(bad_form)?;
    let marker = format!("\r\n--{delimiter}");
    let mut rest = bytes
        .strip_prefix(&marker.as_bytes()[2..])
        .ok_or_else(bad_form)?;
    let mut entries = vec![];
    while !rest.starts_with(b"--") {
        rest = rest.strip_prefix(b"\r\n").ok_or_else(bad_form)?;
        let end = rest
            .windows(4)
            .position(|v| v == b"\r\n\r\n")
            .ok_or_else(bad_form)?;
        let headers = std::str::from_utf8(&rest[..end]).map_err(|_| bad_form())?;
        let header = |key: &str| {
            headers
                .split("\r\n")
                .filter_map(|line| line.split_once(':'))
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v.trim())
        };
        let disposition = header("content-disposition").ok_or_else(bad_form)?;
        if !disposition
            .split(';')
            .next()
            .unwrap()
            .trim()
            .eq_ignore_ascii_case("form-data")
        {
            return Err(bad_form().into());
        }
        let name = parameter(disposition, "name").ok_or_else(bad_form)?;
        rest = &rest[end + 4..];
        let size = rest
            .windows(marker.len() + 2)
            .position(|v| {
                v.starts_with(marker.as_bytes()) && (v.ends_with(b"--") || v.ends_with(b"\r\n"))
            })
            .ok_or_else(bad_form)?;
        let data = &rest[..size];
        let value = if let Some(filename) = parameter(disposition, "filename") {
            let mime = header("content-type").unwrap_or("text/plain");
            Entry::File(crate::blob::file_from_bytes(
                filename.into(),
                mime.into(),
                data.to_vec(),
                cx,
            )?)
        } else {
            Entry::Text(String::from_utf8_lossy(data).into_owned())
        };
        entries.push((name.into(), value));
        rest = &rest[size + marker.len()..];
    }
    Ok(entries)
}

pub(crate) fn decode_form(mime: &str, bytes: &[u8], cx: &mut Context) -> JsResult<JsValue> {
    let base = mime.split(';').next().unwrap().trim();
    let entries = if base.eq_ignore_ascii_case("application/x-www-form-urlencoded") {
        text_entries(form::parse(&String::from_utf8_lossy(bytes)))
    } else if base.eq_ignore_ascii_case("multipart/form-data") {
        multipart(mime, bytes, cx)?
    } else {
        return Err(bad_form().into());
    };
    Ok(List::<true>::from_data(
        List {
            entries,
            owner: None,
        },
        cx,
    )?
    .into())
}

// GET submissions normalize both names and values. A file contributes its
// filename, never its contents or a local path.
pub(crate) fn form_query(data: &JsObject) -> JsResult<String> {
    let list = data.downcast_ref::<List<true>>().ok_or_else(bad_form)?;
    let pairs = list
        .entries
        .iter()
        .map(|(k, v)| {
            let text = match v {
                Entry::Text(s) => crlf(s),
                Entry::File(f) => crlf(&crate::blob::file_parts(f).0),
            };
            (crlf(k), text)
        })
        .collect::<Vec<_>>();
    Ok(form::serialize_fields(
        pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())),
    ))
}
