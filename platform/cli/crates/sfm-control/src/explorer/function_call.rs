use super::ExplorerParseError;

#[derive(Debug)]
pub(super) struct FunctionCall {
    pub(super) name: String,
    pub(super) arguments: Vec<String>,
}

impl FunctionCall {
    pub(super) fn parse(text: &str) -> Result<Self, ExplorerParseError> {
        let first_open = text.find('(').ok_or_else(|| {
            ExplorerParseError::new(
                "expression.invalid-function",
                "expected function expression",
                0,
            )
        })?;
        if first_open == 0 || !text.ends_with(')') {
            return Err(ExplorerParseError::new(
                "expression.invalid-function",
                "expected function expression",
                0,
            ));
        }
        let name = text[..first_open].to_ascii_lowercase();
        if !name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || matches!(byte, b'-' | b'_'))
        {
            return Err(ExplorerParseError::new(
                "expression.invalid-function",
                "function name contains an unsupported character",
                0,
            ));
        }
        let body = &text[first_open + 1..text.len() - 1];
        Ok(Self {
            name,
            arguments: split_arguments(body, first_open + 1)?,
        })
    }

    pub(super) fn require_arity(
        &self,
        expected: usize,
        code: &'static str,
    ) -> Result<(), ExplorerParseError> {
        if self.arguments.len() == expected {
            Ok(())
        } else {
            Err(ExplorerParseError::new(
                code,
                format!("{} requires exactly {expected} argument(s)", self.name),
                0,
            ))
        }
    }
}

fn split_arguments(body: &str, source_offset: usize) -> Result<Vec<String>, ExplorerParseError> {
    if body.is_empty() {
        return Ok(Vec::new());
    }
    let mut answer = Vec::new();
    let mut depth = 0_i32;
    let mut start = 0;
    for (index, byte) in body.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth < 0 {
                    return Err(ExplorerParseError::new(
                        "expression.unbalanced",
                        "expression contains an unmatched closing parenthesis",
                        source_offset + index,
                    ));
                }
            }
            b',' if depth == 0 => {
                push_argument(&mut answer, body, start, index, source_offset)?;
                start = index + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err(ExplorerParseError::new(
            "expression.unbalanced",
            "expression contains an unmatched opening parenthesis",
            source_offset + body.len(),
        ));
    }
    push_argument(&mut answer, body, start, body.len(), source_offset)?;
    Ok(answer)
}

fn push_argument(
    answer: &mut Vec<String>,
    body: &str,
    start: usize,
    end: usize,
    source_offset: usize,
) -> Result<(), ExplorerParseError> {
    if start == end {
        return Err(ExplorerParseError::new(
            "expression.empty-argument",
            "expression contains an empty argument",
            source_offset + start,
        ));
    }
    let value = &body[start..end];
    if value.trim() != value {
        return Err(ExplorerParseError::new(
            "expression.unescaped-whitespace",
            "canonical expressions do not contain unescaped whitespace",
            source_offset + start,
        ));
    }
    answer.push(value.to_owned());
    Ok(())
}
