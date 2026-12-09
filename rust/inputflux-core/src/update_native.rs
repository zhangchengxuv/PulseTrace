//! Native update primitives retain the existing trust and parsing boundaries.
use serde_json::{Value, json};
use std::ptr;
use windows::{
    Win32::{Data::Xml::XmlLite::*, System::Com::IMalloc, UI::Shell::SHCreateMemStream},
    core::{Interface, PCWSTR, w},
};

type ResultOf<T> = Result<T, String>;
fn text(reader: &IXmlReader, field: u8) -> ResultOf<String> {
    let mut pointer = PCWSTR::null();
    let mut count = 0;
    // SAFETY: initialized output slots receive a reader-owned string, copied
    // before any other reader operation can invalidate the borrowed pointer.
    let result = unsafe {
        match field {
            0 => reader.GetLocalName(&mut pointer, Some(&mut count)),
            1 => reader.GetNamespaceUri(&mut pointer, Some(&mut count)),
            _ => reader.GetValue(&mut pointer, Some(&mut count)),
        }
    };
    result.map_err(|_| {
        if field == 2 {
            "Invalid release feed value"
        } else {
            "Invalid release feed node"
        }
    })?;
    if count == 0 {
        return Ok(String::new());
    }
    if pointer.is_null() || count > 2 * 1024 * 1024 {
        return Err("Invalid release feed value".into());
    }
    // SAFETY: successful reader result borrows count UTF-16 units from its input.
    Ok(String::from_utf16_lossy(unsafe {
        std::slice::from_raw_parts(pointer.0, count as usize)
    }))
}
fn attribute(reader: &IXmlReader, name: PCWSTR) -> ResultOf<String> {
    // SAFETY: terminated static attribute name, no namespace. S_FALSE means
    // absent, while only S_OK moves the cursor and requires MoveToElement.
    if unsafe { reader.MoveToAttributeByName(name, PCWSTR::null()) }.0 == 0 {
        let value = text(reader, 2)?;
        // SAFETY: the reader is currently on the attribute selected above.
        let _ = unsafe { reader.MoveToElement() };
        Ok(value)
    } else {
        Ok(String::new())
    }
}
pub(crate) fn github_feed_version(xml: &[u8], channel: &str) -> ResultOf<String> {
    if !matches!(channel, "stable" | "preview") || xml.is_empty() || xml.len() > 2 * 1024 * 1024 {
        return Err("Invalid release feed".into());
    }
    // SAFETY: SHCreateMemStream copies this bounded input, preserving original
    // XML byte encodings (including UTF-16 BOM) rather than forcing UTF-8 JSON.
    let stream =
        unsafe { SHCreateMemStream(Some(xml)) }.ok_or("Release feed reader unavailable")?;
    let mut raw = ptr::null_mut();
    // SAFETY: fixed interface IID and initialized output pointer; no custom allocator.
    unsafe { CreateXmlReader(&IXmlReader::IID, &mut raw, None::<&IMalloc>) }
        .map_err(|_| "Release feed reader unavailable")?;
    if raw.is_null() {
        return Err("Release feed reader unavailable".into());
    }
    // SAFETY: successful creation transferred exactly one owned IXmlReader reference.
    let reader = unsafe { IXmlReader::from_raw(raw) };
    // SAFETY: fixed documented parser properties prohibit DTD/entities and cap
    // depth. Stream remains alive until after the reader releases its input.
    unsafe {
        reader
            .SetProperty(
                XmlReaderProperty_DtdProcessing.0 as u32,
                Some(DtdProcessing_Prohibit.0 as isize),
            )
            .and_then(|_| reader.SetProperty(XmlReaderProperty_MaxElementDepth.0 as u32, Some(64)))
            .and_then(|_| reader.SetInput(&stream))
    }
    .map_err(|_| "Invalid release feed")?;
    let (mut latest, mut feed, mut in_entry) = (String::new(), false, false);
    let mut latest_parts = Value::Null;
    loop {
        let mut node = XmlNodeType_None;
        // SAFETY: owned initialized node output and a configured live reader.
        let status = unsafe { reader.Read(Some(&mut node)) };
        if status.0 != 0 {
            if status.0 != 1 || !feed || latest.is_empty() {
                return Err("No verified version in release feed".into());
            }
            return Ok(latest);
        }
        if node != XmlNodeType_Element && node != XmlNodeType_EndElement {
            continue;
        }
        // SAFETY: the reader just reported a current element/end-element node.
        let depth = unsafe { reader.GetDepth() }.unwrap_or(0);
        let name = text(&reader, 0)?;
        let atom = text(&reader, 1)? == "http://www.w3.org/2005/Atom";
        if depth == 0 {
            if !atom || name != "feed" {
                return Err("Invalid release feed root".into());
            }
            feed = true;
        }
        if atom && depth == 1 && name == "entry" {
            in_entry = node == XmlNodeType_Element;
        }
        if node != XmlNodeType_Element || !atom || !in_entry || depth != 2 || name != "link" {
            continue;
        }
        let href = attribute(&reader, w!("href"))?;
        let rel = attribute(&reader, w!("rel"))?;
        if rel != "alternate" {
            continue;
        }
        let Some(version) =
            href.strip_prefix("https://github.com/zhangchengxuv/PulseTrace/releases/tag/v")
        else {
            continue;
        };
        if !version.is_ascii() {
            continue;
        }
        let Ok(parts) = crate::update::call("parse", &json!({"text":version})) else {
            continue;
        };
        if channel == "stable" && parts["pre"].as_array().is_some_and(|p| !p.is_empty()) {
            continue;
        }
        if latest.is_empty()
            || crate::update::call("compare", &json!({"a":parts,"b":latest_parts}))?
                .as_i64()
                .unwrap_or(0)
                > 0
        {
            latest = version.into();
            latest_parts = parts;
        }
    }
}
