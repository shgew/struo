use std::collections::HashSet;

use anyhow::{ensure, Context, Result};
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::name::{Namespace, ResolveResult};
use quick_xml::reader::NsReader;
use serde_json::{Map, Value as JsonValue};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;

use crate::analysis::values::json_to_value;

const MAX_SOURCE_BYTES: usize = 4 * 1024 * 1024;
const MAX_DEPTH: usize = 64;
const MAX_NODES: usize = 32_768;
const MAX_CONTENT_BYTES: usize = 2 * 1024 * 1024;
const MAX_NAMESPACE_BINDINGS: usize = 128;
const MAX_EXPANDED_NAME_BYTES: usize = 16 * 1024 * 1024;

#[starlark_module]
pub(super) fn xml_globals(builder: &mut GlobalsBuilder) {
    fn xml_decode<'v>(
        text: &str,
        #[starlark(require = named, default = false)] preserve_comments: bool,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let value = decode(text, preserve_comments).context("xml_decode failed")?;
        Ok(json_to_value(eval.heap(), &value))
    }
}

struct Element {
    name: String,
    attributes: Map<String, JsonValue>,
    text: String,
    children: Vec<JsonValue>,
    comments: Option<Vec<String>>,
}

impl Element {
    fn into_value(self) -> JsonValue {
        let mut value = serde_json::json!({
            "name": self.name,
            "attributes": self.attributes,
            "text": self.text,
            "children": self.children,
        });
        if let Some(comments) = self.comments {
            value["comments"] =
                JsonValue::Array(comments.into_iter().map(JsonValue::String).collect());
        }
        value
    }
}

fn decode(source: &str, preserve_comments: bool) -> Result<JsonValue> {
    ensure!(source.len() <= MAX_SOURCE_BYTES, "source exceeds 4 MiB");
    ensure!(source.chars().all(xml_char), "invalid XML 1.0 character");
    let ascii = source.is_ascii();
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut reader = NsReader::from_str(source);
    reader.config_mut().enable_all_checks(true);
    reader
        .resolver_mut()
        .set_max_namespace_bindings(MAX_NAMESPACE_BINDINGS);
    let mut stack: Vec<Element> = Vec::new();
    let mut root = None;
    let mut nodes = 0;
    let mut remaining = MAX_CONTENT_BYTES;
    let mut expanded_name_remaining = MAX_EXPANDED_NAME_BYTES;
    let mut first = true;
    loop {
        let event = reader.read_event()?;
        match event {
            Event::Start(ref tag) | Event::Empty(ref tag) => {
                ensure!(stack.len() < MAX_DEPTH, "element depth exceeds 64");
                ensure!(nodes < MAX_NODES, "element count exceeds 32768");
                ensure!(root.is_none(), "multiple root elements");
                nodes += 1;
                let mut element =
                    element(tag, &reader, &mut remaining, &mut expanded_name_remaining)?;
                element.comments = preserve_comments.then(Vec::new);
                if matches!(event, Event::Empty(_)) {
                    attach(element, &mut stack, &mut root);
                } else {
                    stack.push(element);
                }
            }
            Event::End(_) => {
                let element = stack.pop().context("unmatched closing element")?;
                attach(element, &mut stack, &mut root);
            }
            Event::Text(text) => {
                ensure!(!text.contains("]]>"), "CDATA terminator in text");
                if let Some(element) = stack.last_mut() {
                    append_literal(&mut element.text, &text, false, &mut remaining)?;
                } else {
                    ensure!(text.chars().all(xml_space), "text outside root element");
                }
            }
            Event::CData(text) => {
                let element = stack.last_mut().context("CDATA outside root element")?;
                append_literal(&mut element.text, &text, false, &mut remaining)?;
            }
            Event::GeneralRef(reference) => {
                let element = stack.last_mut().context("reference outside root element")?;
                append_reference(&mut element.text, &reference, &mut remaining)?;
            }
            Event::Decl(declaration) => {
                ensure!(first, "XML declaration must be first");
                validate_declaration(declaration.as_ref(), ascii)?;
            }
            Event::PI(instruction) => {
                validate_name(instruction.target())?;
                ensure!(
                    !instruction.target().eq_ignore_ascii_case("xml"),
                    "reserved processing instruction target"
                );
            }
            Event::Comment(text) => {
                if let Some(comments) = stack
                    .last_mut()
                    .and_then(|element| element.comments.as_mut())
                {
                    let mut comment = String::new();
                    append_literal(&mut comment, &text, false, &mut remaining)?;
                    comments.push(comment);
                }
            }
            Event::DocType(_) => anyhow::bail!("DTD and entity declarations are not supported"),
            Event::Eof => break,
        }
        first = false;
    }
    ensure!(stack.is_empty(), "incomplete XML document");
    root.context("missing root element")
}

fn validate_declaration(declaration: &str, ascii: bool) -> Result<()> {
    let tag = BytesStart::from_content(declaration, 3);
    validate_attribute_separators(&tag)?;
    let mut position = 0;
    for attribute in tag.attributes().with_checks(false) {
        let attribute = attribute?;
        match attribute.key.as_ref() {
            "version" => {
                ensure!(
                    position == 0 && attribute.value == "1.0",
                    "only XML 1.0 is supported"
                );
                position = 1;
            }
            "encoding" => {
                let encoding = attribute.value.as_ref();
                let compatible = ascii
                    && ["US-ASCII", "ISO-8859-1", "latin1", "windows-1252"]
                        .iter()
                        .any(|name| encoding.eq_ignore_ascii_case(name));
                ensure!(
                    position == 1 && (encoding.eq_ignore_ascii_case("UTF-8") || compatible),
                    "encoding must be UTF-8, or US-ASCII, ISO-8859-1, latin1 or windows-1252 with ASCII-only source"
                );
                position = 2;
            }
            "standalone" => {
                ensure!(
                    (position == 1 || position == 2)
                        && matches!(attribute.value.as_ref(), "yes" | "no"),
                    "invalid standalone declaration"
                );
                position = 3;
            }
            _ => anyhow::bail!("unsupported XML declaration attribute"),
        }
    }
    ensure!(position != 0, "missing XML version");
    Ok(())
}

fn attach(element: Element, stack: &mut [Element], root: &mut Option<JsonValue>) {
    let value = element.into_value();
    if let Some(parent) = stack.last_mut() {
        parent.children.push(value);
    } else {
        *root = Some(value);
    }
}

fn element(
    tag: &BytesStart<'_>,
    reader: &NsReader<&[u8]>,
    remaining: &mut usize,
    expanded_name_remaining: &mut usize,
) -> Result<Element> {
    validate_attribute_separators(tag)?;
    let name = tag.name();
    validate_name(name.as_ref())?;
    ensure!(
        !name.as_ref().starts_with("xmlns:"),
        "reserved element prefix"
    );
    namespace(reader.resolver().resolve_element(name).0)?;
    let mut attributes = Map::new();
    let mut expanded = HashSet::new();
    for attribute in tag.attributes().with_checks(false) {
        let attribute = attribute?;
        let key = attribute.key.as_ref();
        validate_name(key)?;
        ensure!(
            !attribute.value.contains('<'),
            "unescaped less-than in attribute"
        );
        if key == "xmlns" || key.starts_with("xmlns:") {
            ensure!(
                !attribute.value.contains(['&', '\r', '\n', '\t']),
                "escaped or normalized namespace declarations are not supported"
            );
            ensure!(
                key == "xmlns" || !attribute.value.is_empty(),
                "empty prefix binding is not supported"
            );
            ensure!(
                !matches!(
                    attribute.value.as_ref(),
                    "http://www.w3.org/2000/xmlns/" | "http://www.w3.org/XML/1998/namespace"
                ) || key == "xmlns:xml",
                "reserved namespace binding"
            );
        } else {
            let (binding, local) = reader.resolver().resolve_attribute(attribute.key);
            let binding = namespace(binding)?;
            let work = binding.as_ref().map_or(0, |ns| ns.0.len()) + local.as_ref().len();
            ensure!(
                work <= *expanded_name_remaining,
                "expanded-name work exceeds 16 MiB"
            );
            *expanded_name_remaining -= work;
            ensure!(
                expanded.insert((binding.map(|ns| ns.0), local.into_inner())),
                "duplicate expanded attribute name"
            );
        }
        let mut value = String::new();
        let mut raw = attribute.value.as_ref();
        while let Some(start) = raw.find('&') {
            append_literal(&mut value, &raw[..start], true, remaining)?;
            raw = &raw[start..];
            let end = raw.find(';').context("unclosed attribute reference")? + 1;
            append_reference(&mut value, &BytesRef::new(&raw[1..end - 1]), remaining)?;
            raw = &raw[end..];
        }
        append_literal(&mut value, raw, true, remaining)?;
        ensure!(
            attributes
                .insert(key.to_owned(), JsonValue::String(value))
                .is_none(),
            "duplicate attribute name"
        );
    }
    Ok(Element {
        name: name.as_ref().to_owned(),
        attributes,
        text: String::new(),
        children: Vec::new(),
        comments: None,
    })
}

fn validate_attribute_separators(tag: &BytesStart<'_>) -> Result<()> {
    let raw = tag.attributes_raw().as_bytes();
    let whitespace = |byte: u8| matches!(byte, b' ' | b'\t' | b'\r' | b'\n');
    ensure!(
        raw.first().is_none_or(|byte| whitespace(*byte)),
        "XML attributes require whitespace separators"
    );
    let mut quote = None;
    for (index, byte) in raw.iter().copied().enumerate() {
        if quote == Some(byte) {
            ensure!(
                raw.get(index + 1).is_none_or(|byte| whitespace(*byte)),
                "XML attributes require whitespace separators"
            );
            quote = None;
        } else if quote.is_none() && matches!(byte, b'\'' | b'"') {
            quote = Some(byte);
        }
    }
    Ok(())
}

fn namespace(result: ResolveResult<'_>) -> Result<Option<Namespace<'_>>> {
    Ok(result.try_into()?)
}

fn append_reference(
    output: &mut String,
    reference: &BytesRef<'_>,
    remaining: &mut usize,
) -> Result<()> {
    let character = if let Some(character) = reference.resolve_char_ref()? {
        character
    } else {
        quick_xml::escape::resolve_xml_entity(reference)
            .and_then(|text| text.chars().next())
            .context("unknown XML entity")?
    };
    ensure!(xml_char(character), "invalid XML character reference");
    append(output, character.encode_utf8(&mut [0; 4]), remaining)
}

fn append_literal(
    output: &mut String,
    mut text: &str,
    attribute: bool,
    remaining: &mut usize,
) -> Result<()> {
    while let Some(index) =
        text.find(|character| character == '\r' || (attribute && matches!(character, '\n' | '\t')))
    {
        append(output, &text[..index], remaining)?;
        let crlf =
            text.as_bytes()[index] == b'\r' && text.as_bytes().get(index + 1) == Some(&b'\n');
        append(output, if attribute { " " } else { "\n" }, remaining)?;
        text = &text[index + if crlf { 2 } else { 1 }..];
    }
    append(output, text, remaining)
}

fn append(output: &mut String, text: &str, remaining: &mut usize) -> Result<()> {
    ensure!(
        text.len() <= *remaining,
        "text, attribute values, and preserved comments exceed 2 MiB"
    );
    *remaining -= text.len();
    output.push_str(text);
    Ok(())
}

fn xml_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\r' | '\n')
}

fn xml_char(character: char) -> bool {
    matches!(character, '\t' | '\r' | '\n' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
}

fn name_start(character: char) -> bool {
    matches!(character, 'A'..='Z' | '_' | 'a'..='z' | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}' | '\u{f8}'..='\u{2ff}' | '\u{370}'..='\u{37d}' | '\u{37f}'..='\u{1fff}' | '\u{200c}'..='\u{200d}' | '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}' | '\u{3001}'..='\u{d7ff}' | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}' | '\u{10000}'..='\u{effff}')
}

fn validate_name(name: &str) -> Result<()> {
    let mut parts = name.split(':');
    let valid = |part: &str| {
        let mut characters = part.chars();
        characters.next().is_some_and(name_start)
            && characters.all(|character| name_start(character) || matches!(character, '-' | '.' | '0'..='9' | '\u{b7}' | '\u{300}'..='\u{36f}' | '\u{203f}'..='\u{2040}'))
    };
    ensure!(
        parts.next().is_some_and(valid) && parts.next().is_none_or(valid) && parts.next().is_none(),
        "invalid qualified XML name"
    );
    Ok(())
}
