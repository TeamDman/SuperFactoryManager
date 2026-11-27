//! Read one JSON document, preserving member order and rejecting ambiguous JSON pointers.

use eyre::OptionExt as _;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet_format::FieldKey;
use facet_format::FormatParser;
use facet_format::ParseEventKind;
use facet_format::ScalarValue;
use facet_json::JsonParser;
use facet_value::VArray;
use facet_value::VObject;
use facet_value::Value;
use std::borrow::Cow;
use std::ops::Range;

enum Container<'a> {
    Array(VArray, usize),
    Object(VObject, Option<Cow<'a, str>>, usize),
}

pub(super) fn parse_json(input: &str) -> Result<Value> {
    Ok(parse_json_with_member_span(input, None)?.0)
}

/// Return the original byte range of a requested root member alongside its parsed document.
pub(super) fn parse_json_with_member_span(
    input: &str,
    member: Option<&str>,
) -> Result<(Value, Option<Range<usize>>)> {
    let mut parser = JsonParser::<true>::new(input.as_bytes());
    let mut parents = Vec::new();
    let mut member_span = None;
    while let Some(event) = parser.next_event()? {
        let start = event.span.offset as usize;
        let end = start + event.span.len as usize;
        let (start, value) = match event.kind {
            ParseEventKind::StructStart(_) => {
                parents.push(Container::Object(VObject::new(), None, start));
                continue;
            }
            ParseEventKind::SequenceStart(_) => {
                parents.push(Container::Array(VArray::new(), start));
                continue;
            }
            ParseEventKind::FieldKey(FieldKey::Name(name)) => {
                let Some(Container::Object(_, key, _)) = parents.last_mut() else {
                    return Err(eyre!("JSON field outside an object"));
                };
                *key = Some(name);
                continue;
            }
            ParseEventKind::StructEnd | ParseEventKind::SequenceEnd => {
                let prefix = &input[..event.span.offset as usize];
                ensure!(
                    !prefix.trim_ascii_end().ends_with(','),
                    "trailing comma in JSON"
                );
                match parents.pop().ok_or_eyre("unexpected JSON container end")? {
                    Container::Object(object, _, start) => (start, object.into_value()),
                    Container::Array(array, start) => (start, array.into_value()),
                }
            }
            ParseEventKind::Scalar(scalar) => (
                start,
                match scalar {
                    ScalarValue::Null => Value::NULL,
                    ScalarValue::Bool(v) => v.into(),
                    ScalarValue::Str(v) => v.as_ref().into(),
                    ScalarValue::I64(v) => v.into(),
                    ScalarValue::U64(v) => v.into(),
                    ScalarValue::I128(v) => v.into(),
                    ScalarValue::U128(v) => v.into(),
                    ScalarValue::F64(v) => v.into(),
                    _ => return Err(eyre!("unexpected JSON scalar")),
                },
            ),
            _ => return Err(eyre!("unexpected JSON event")),
        };
        let is_root_member = parents.len() == 1;
        match parents.last_mut() {
            Some(Container::Array(array, _)) => array.push(value),
            Some(Container::Object(object, key, _)) => {
                let name = key.take().ok_or_eyre("missing JSON member name")?;
                if is_root_member && member == Some(name.as_ref()) {
                    member_span = Some(start..end);
                }
                ensure!(
                    object.insert(name.as_ref(), value).is_none(),
                    "duplicate JSON member {name:?}"
                );
            }
            None => {
                ensure!(
                    input.as_bytes()[end..]
                        .iter()
                        .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n')),
                    "trailing bytes after JSON document"
                );
                return Ok((value, member_span));
            }
        }
    }
    Err(eyre!("expected a JSON document"))
}
