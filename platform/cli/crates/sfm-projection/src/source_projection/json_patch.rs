//! RFC 6902 operations on the JSON emitted before an active `json_patch` directive.

use super::strict_json::parse_json;
use eyre::OptionExt as _;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_value::DestructuredMut;
use facet_value::DestructuredRef;
use facet_value::VNumber;
use facet_value::Value;

#[derive(Facet)]
#[facet(tag = "op", rename_all = "snake_case")]
#[repr(u8)]
enum Operation {
    Add { path: String, value: Value },
    Remove { path: String },
    Replace { path: String, value: Value },
    Move { from: String, path: String },
    Copy { from: String, path: String },
    Test { path: String, value: Value },
}

pub(super) fn render_json_patches(text: &str, sections: &[(usize, usize)]) -> Result<String> {
    let (first_line, base_end) = sections[0];
    let base = &text[..base_end];
    let whole_file = base.trim_ascii().is_empty();
    let mut modified = false;
    let mut document = Document(Some(if whole_file {
        Value::NULL
    } else {
        parse_json(base)
            .wrap_err_with(|| format!("line {first_line}: invalid JSON before json_patch"))?
    }));
    for (index, &(line, start)) in sections.iter().enumerate() {
        let end = sections
            .get(index + 1)
            .map_or(text.len(), |&(_, offset)| offset);
        let operations: Vec<Operation> = parse_json(&text[start..end])
            .and_then(|value| Ok(facet_value::from_value(value)?))
            .wrap_err_with(|| format!("line {line}: expected an RFC 6902 operation array"))?;
        for (index, operation) in operations.into_iter().enumerate() {
            modified |= !matches!(operation, Operation::Test { .. });
            document
                .apply(operation)
                .wrap_err_with(|| format!("line {line}: json_patch operation {index}"))?;
        }
    }
    if !modified && !whole_file {
        return Ok(base.to_owned());
    }
    let value = document
        .0
        .ok_or_eyre("json_patch removed the document without replacing it")?;
    let mut rendered = facet_json::to_string_pretty(&value)?;
    if (if whole_file { text } else { base }).ends_with('\n') {
        rendered.push('\n');
    }
    Ok(rendered)
}

/// An empty JSON pointer addresses the whole document. A removed root can be
/// recreated by a subsequent add in the same operation sequence.
struct Document(Option<Value>);

impl Document {
    fn at(&mut self, path: &[String]) -> Result<&mut Value> {
        let mut value = self.0.as_mut().ok_or_eyre("JSON document has no root")?;
        for token in path {
            value = match value.destructure_mut() {
                DestructuredMut::Array(array) => array.get_mut(array_index(token)?),
                DestructuredMut::Object(object) => object.get_mut(token),
                _ => None,
            }
            .ok_or_else(|| eyre!("JSON pointer member {token:?} does not exist"))?;
        }
        Ok(value)
    }

    fn add(&mut self, path: &[String], value: Value) -> Result<()> {
        let Some((key, parent)) = path.split_last() else {
            self.0 = Some(value);
            return Ok(());
        };
        let target = self.at(parent)?;
        if let Some(array) = target.as_array_mut() {
            let index = if key == "-" {
                array.len()
            } else {
                array_index(key)?
            };
            ensure!(
                index <= array.len(),
                "JSON array insertion index {index} exceeds its length"
            );
            array.insert(index, value);
        } else {
            target
                .as_object_mut()
                .ok_or_eyre("JSON pointer parent must be an object or array")?
                .insert(key.as_str(), value);
        }
        Ok(())
    }

    fn remove(&mut self, path: &[String]) -> Result<Value> {
        let Some((key, parent)) = path.split_last() else {
            return self.0.take().ok_or_eyre("JSON document has no root");
        };
        let target = self.at(parent)?;
        if let Some(array) = target.as_array_mut() {
            array.remove(array_index(key)?)
        } else {
            target.as_object_mut().and_then(|object| object.remove(key))
        }
        .ok_or_else(|| eyre!("cannot remove missing JSON member {key:?}"))
    }

    fn apply(&mut self, operation: Operation) -> Result<()> {
        match operation {
            Operation::Add { path, value } => self.add(&pointer(&path)?, value)?,
            Operation::Remove { path } => {
                self.remove(&pointer(&path)?)?;
            }
            Operation::Replace { path, value } => *self.at(&pointer(&path)?)? = value,
            Operation::Move { from, path } => {
                let from = pointer(&from)?;
                let path = pointer(&path)?;
                ensure!(
                    path == from || !path.starts_with(&from),
                    "cannot move a JSON value inside itself"
                );
                if path == from {
                    self.at(&from)?;
                } else {
                    let value = self.remove(&from)?;
                    self.add(&path, value)?;
                }
            }
            Operation::Copy { from, path } => {
                let value = self.at(&pointer(&from)?)?.clone();
                self.add(&pointer(&path)?, value)?;
            }
            Operation::Test { path, value } => {
                ensure!(
                    json_equal(self.at(&pointer(&path)?)?, &value),
                    "JSON test failed at {path:?}"
                );
            }
        }
        Ok(())
    }
}

fn json_equal(left: &Value, right: &Value) -> bool {
    match (left.destructure_ref(), right.destructure_ref()) {
        (DestructuredRef::Number(a), DestructuredRef::Number(b))
            if a.is_float() != b.is_float() =>
        {
            let (integer, float) = if a.is_float() { (b, a) } else { (a, b) };
            exact_integer_eq_float(integer, float.to_f64_lossy())
        }
        (DestructuredRef::Array(a), DestructuredRef::Array(b)) => {
            a.len() == b.len()
                && a.as_slice()
                    .iter()
                    .zip(b.as_slice())
                    .all(|(a, b)| json_equal(a, b))
        }
        (DestructuredRef::Object(a), DestructuredRef::Object(b)) => {
            a.len() == b.len()
                && a.iter().all(|(key, val)| {
                    b.get(key.as_str())
                        .is_some_and(|other| json_equal(val, other))
                })
        }
        _ => left == right,
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "The float must be integral, and each branch checks its sign and integer range before converting."
)]
fn exact_integer_eq_float(integer: &VNumber, float: f64) -> bool {
    // Casting an integer greater than 2^53 to f64 can round it onto a neighbor.
    if float.fract() != 0.0 {
        return false;
    }
    if float < 0.0 {
        float >= (-2f64).powi(127) && integer.to_i128() == Some(float as i128)
    } else {
        float < 2f64.powi(128) && integer.to_u128() == Some(float as u128)
    }
}

fn pointer(source: &str) -> Result<Vec<String>> {
    if source.is_empty() {
        return Ok(Vec::new());
    }
    source
        .strip_prefix('/')
        .ok_or_eyre("JSON pointer must be empty or start with '/'")?
        .split('/')
        .map(|token| {
            let mut chars = token.chars();
            let mut decoded = String::with_capacity(token.len());
            while let Some(ch) = chars.next() {
                decoded.push(match ch {
                    '~' => match chars.next() {
                        Some('0') => '~',
                        Some('1') => '/',
                        _ => return Err(eyre!("invalid '~' escape in JSON pointer {source:?}")),
                    },
                    other => other,
                });
            }
            Ok(decoded)
        })
        .collect()
}

fn array_index(token: &str) -> Result<usize> {
    ensure!(
        token == "0"
            || (!token.is_empty()
                && !token.starts_with('0')
                && token.bytes().all(|b| b.is_ascii_digit())),
        "invalid JSON array index {token:?}"
    );
    Ok(token.parse()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(base: &str, operations: &str) -> Result<String> {
        let input = format!("{base}{operations}");
        render_json_patches(&input, &[(1, base.len())])
    }

    #[test]
    fn operations_use_rfc_pointers_and_apply_in_order() -> Result<()> {
        let base = r#"{"z":3,"a/b":{"~1":[0,1,2]},"old":true}"#;
        let ops = r#"[
            {"op":"test","path":"/a~1b/~01/0","value":0.0},
            {"op":"move","from":"/a~1b/~01/0","path":"/a~1b/~01/2"},
            {"op":"copy","from":"/a~1b/~01","path":"/~0"},
            {"op":"add","path":"/~0/-","value":null,"unused":0},
            {"op":"remove","path":"/old"},
            {"op":"replace","path":"/a~1b","value":{"":false}},
            {"op":"test","path":"","value":{"~":[1,2,0,null],"a/b":{"":false},"z":3}},
            {"op":"copy","from":"/a~1b/","path":""}
        ]"#;
        assert_eq!(patch(base, ops)?, "false");
        assert_eq!(
            patch(
                "[]",
                r#"[{"op":"remove","path":""},{"op":"add","path":"","value":42}]"#
            )?,
            "42"
        );
        Ok(())
    }

    #[test]
    fn bad_patch_sequences_never_return_partial_output() {
        drop(
            patch(
                r"[9007199254740993]",
                r#"[{"op":"test","path":"","value":[9007199254740992.0]}]"#,
            )
            .unwrap_err(),
        );
        for invalid in [
            r#"{"op":"test","path":"/v","value":[]}"#,
            r#"{"op":"remove","path":"/v/01"}"#,
            r#"{"op":"replace","path":"/missing","value":[]}"#,
            r#"{"op":"move","from":"/v","path":"/v/0"}"#,
            r#"{"op":"copy","from":"/~2","path":"/v"}"#,
            r#"{"op":"add","path":"/v/2","value":4}"#,
            r#"{"op":"add","op":"remove","path":"/v","value":null}"#,
            r#"{"op":"remove","path":"/v","path":"/v"}"#,
            r#"{"op":"add","path":"/v"}"#,
            r#"{"op":"add","path":"v","value":0}"#,
        ] {
            let operations = format!(r#"[{{"op":"add","path":"/v","value":[1]}},{invalid}]"#);
            assert!(patch("{}", &operations).is_err(), "accepted {invalid}");
        }
    }

    #[test]
    fn empty_patch_preserves_base_bytes() -> Result<()> {
        let base = "{ \"z\": 2, \"a\": null }\r\n";
        assert_eq!(patch(base, "[]")?, base);
        Ok(())
    }

    #[test]
    fn patch_requires_complete_json_documents_with_unique_member_names() {
        for (base, ops) in [
            ("null null", "[]"),
            ("null", "[]garbage"),
            ("null", "[] false"),
            (r#"{"value":true, }"#, "[]"),
            ("null", r#"[{"op":"test","path":"","value":null},]"#),
            (
                r#"{"a":{"x":1,"\u0078":2}}"#,
                r#"[{"op":"remove","path":"/a/x"}]"#,
            ),
            ("null", r#"[{"op":"add","path":"","value":{"x":1,"x":2}}]"#),
        ] {
            assert!(patch(base, ops).is_err(), "accepted {base} with {ops}");
        }
    }

    #[test]
    fn whole_file_patch_starts_with_null_and_uses_the_patch_final_newline() -> Result<()> {
        assert_eq!(patch("\r\n", "[]\n")?, "null\n");
        assert_eq!(
            patch("", r#"[{"op":"test","path":"","value":null}]"#)?,
            "null"
        );
        let ops = r#"[
            {"op":"replace","path":"","value":{"z":[]}},
            {"op":"add","path":"/z/-","value":"a"}
        ]"#;
        assert_eq!(patch("", ops)?, "{\n  \"z\": [\n    \"a\"\n  ]\n}");
        drop(patch("", r#"[{"op":"add","path":"/missing","value":0}]"#).unwrap_err());
        Ok(())
    }
}
