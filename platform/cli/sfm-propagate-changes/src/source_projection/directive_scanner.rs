//! Parse complete SFM directive lines and keep all intervening source text verbatim.

use super::source_reference::SourceReference;
use crate::sfm_template::Condition;
use crate::sfm_template::INTERPOLATION_PREFIX;
use crate::sfm_template::is_field_path;
use std::collections::BTreeMap;
use std::mem::take;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ScannedSource<'a> {
    Identity(&'a str),
    Template(ScannedTemplate),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ScannedTemplate {
    pub(super) file_directives: Vec<ProjectFileDirective>,
    pub(super) base64_output: bool,
    pub(super) instructions: Vec<(usize, Instruction)>,
    pub(crate) referenced_conditions: BTreeMap<String, usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Instruction {
    Text(String),
    Reference(SourceReference),
    If(Condition),
    Elsif(Condition),
    Case(String),
    When(Vec<String>),
    Else,
    End,
    NoFinalNewline,
    Crlf,
    JsonPatch,
}

#[derive(Debug)]
struct ControlBlock {
    opened_at_line: usize,
    has_else: bool,
    kind: BlockKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockKind {
    If,
    Case { has_when: bool },
}

impl ControlBlock {
    fn name(&self) -> &'static str {
        match self.kind {
            BlockKind::If => "if",
            BlockKind::Case { .. } => "case",
        }
    }

    fn end_name(&self) -> &'static str {
        match self.kind {
            BlockKind::If => "endif",
            BlockKind::Case { .. } => "endcase",
        }
    }
}

#[derive(Clone, Debug, Eq, facet::Facet, PartialEq)]
pub(super) struct ProjectFileDirective {
    pub(super) expression: Condition,
    pub(super) unless: bool,
    pub(super) output: Option<String>,
}

#[derive(Debug)]
enum Directive<'a> {
    Base64Output,
    JsonPatch,
    NoFinalNewline,
    Crlf,
    ProjectFile(ProjectFileDirective),
    Reference(super::source_reference::SourceReference),
    If(Condition),
    Elsif(Condition),
    Else,
    Endif,
    Case(&'a str),
    When(Vec<&'a str>),
    Endcase,
}

/// Scan a primary `.java` file without interpreting Java strings or braces.
///
/// Boolean `if`/`elsif` directives read registered feature/target names, with
/// bounded `and`/`or` combinations for independently owned declarations.
/// String `case` directives read typed projection metadata; `when` accepts
/// quoted literal alternatives separated by commas or `or`.
/// A line beginning `\{%` emits a literal line beginning `{%`.
pub(crate) fn scan(source: &str) -> eyre::Result<ScannedSource<'_>> {
    scan_with_header(source, &[])
}

pub(super) fn scan_with_header<'a>(
    source: &'a str,
    header: &[ProjectFileDirective],
) -> eyre::Result<ScannedSource<'a>> {
    let mut known = header.iter();
    let mut template = ScannedTemplate::default();
    let mut raw = String::new();
    let mut text_line = 1;
    let mut blocks: Vec<ControlBlock> = Vec::new();
    let mut projected = false;
    let mut in_file_header = true;

    for (index, line) in source.split_inclusive('\n').enumerate() {
        let line_number = index + 1;
        let body = line.strip_suffix('\n').unwrap_or(line);
        let body = body.strip_suffix('\r').unwrap_or(body);
        let trimmed = body.trim();
        let file_condition = is_file_header(trimmed);
        eyre::ensure!(
            !file_condition || (in_file_header && body.starts_with("{%")),
            "line {line_number}: file directives must be leading directives at the start of the line"
        );
        in_file_header &= file_condition;

        if trimmed.starts_with("\\{%") {
            ensure_case_branch(&blocks, line_number, "literal text")?;
            projected = true;
            let escape_at = line.find("\\{%").ok_or_else(|| {
                eyre::eyre!("line {line_number}: escaped directive marker is missing")
            })?;
            raw.push_str(&line[..escape_at]);
            raw.push_str(&line[escape_at + 1..]);
            continue;
        }

        if !trimmed.starts_with("{%") {
            if !trimmed.is_empty() {
                ensure_case_branch(&blocks, line_number, "literal text")?;
            }
            raw.push_str(line);
            continue;
        }

        let directive = if is_project_file_directive(trimmed)
            && let Some(directive) = known.next()
        {
            Directive::ProjectFile(directive.clone())
        } else {
            parse_directive(trimmed, line_number)?
        };
        projected = true;
        flush_text(&mut template, text_line, &mut raw);
        text_line = line_number + 1;
        push_directive(&mut template, &mut blocks, directive, line_number)?;
    }

    if let Some(block) = blocks.last() {
        eyre::bail!(
            "line {}: {} has no matching {}",
            block.opened_at_line,
            block.name(),
            block.end_name()
        );
    }
    if !projected {
        return Ok(ScannedSource::Identity(source));
    }
    flush_text(&mut template, text_line, &mut raw);
    Ok(ScannedSource::Template(template))
}

fn push_directive(
    template: &mut ScannedTemplate,
    blocks: &mut Vec<ControlBlock>,
    directive: Directive<'_>,
    line: usize,
) -> eyre::Result<()> {
    let instruction = match directive {
        Directive::JsonPatch => {
            ensure_case_branch(blocks, line, "json_patch")?;
            Instruction::JsonPatch
        }
        Directive::Crlf => {
            ensure_case_branch(blocks, line, "line_endings")?;
            Instruction::Crlf
        }
        Directive::NoFinalNewline => {
            ensure_case_branch(blocks, line, "no_final_newline")?;
            Instruction::NoFinalNewline
        }
        Directive::Base64Output => {
            eyre::ensure!(
                !template.base64_output,
                "line {line}: duplicate project_file_encoding"
            );
            template.base64_output = true;
            return Ok(());
        }
        Directive::ProjectFile(directive) => {
            record_condition(template, &directive.expression, line);
            template.file_directives.push(directive);
            return Ok(());
        }
        Directive::Reference(reference) => {
            ensure_case_branch(blocks, line, "reference")?;
            Instruction::Reference(reference)
        }
        Directive::If(condition) => {
            ensure_case_branch(blocks, line, "if")?;
            record_condition(template, &condition, line);
            blocks.push(ControlBlock {
                opened_at_line: line,
                has_else: false,
                kind: BlockKind::If,
            });
            Instruction::If(condition)
        }
        Directive::Elsif(condition) => {
            let block = matching_block(blocks, "elsif", "if", line)?;
            ensure_before_else(block, "elsif", line)?;
            record_condition(template, &condition, line);
            Instruction::Elsif(condition)
        }
        Directive::Case(selector) => {
            ensure_case_branch(blocks, line, "case")?;
            blocks.push(ControlBlock {
                opened_at_line: line,
                has_else: false,
                kind: BlockKind::Case { has_when: false },
            });
            Instruction::Case(selector.to_owned())
        }
        Directive::When(values) => {
            let block = matching_block(blocks, "when", "case", line)?;
            ensure_before_else(block, "when", line)?;
            block.kind = BlockKind::Case { has_when: true };
            Instruction::When(values.into_iter().map(str::to_owned).collect())
        }
        Directive::Else => {
            ensure_case_branch(blocks, line, "else")?;
            let block = blocks
                .last_mut()
                .ok_or_else(|| eyre::eyre!("line {line}: else has no matching if or case"))?;
            ensure_before_else(block, "else", line)?;
            block.has_else = true;
            Instruction::Else
        }
        Directive::Endif => {
            matching_block(blocks, "endif", "if", line)?;
            blocks.pop();
            Instruction::End
        }
        Directive::Endcase => {
            ensure_case_branch(blocks, line, "endcase")?;
            matching_block(blocks, "endcase", "case", line)?;
            blocks.pop();
            Instruction::End
        }
    };
    template.instructions.push((line, instruction));
    Ok(())
}

fn record_condition(template: &mut ScannedTemplate, condition: &Condition, line: usize) {
    for name in condition.operands() {
        template
            .referenced_conditions
            .entry(name.to_owned())
            .or_insert(line);
    }
}

fn matching_block<'a>(
    blocks: &'a mut [ControlBlock],
    directive: &str,
    expected: &str,
    line: usize,
) -> eyre::Result<&'a mut ControlBlock> {
    let block = blocks
        .last_mut()
        .ok_or_else(|| eyre::eyre!("line {line}: {directive} has no matching {expected}"))?;
    eyre::ensure!(
        block.name() == expected,
        "line {line}: {directive} cannot close or branch {} opened at line {}; expected {}",
        block.name(),
        block.opened_at_line,
        block.end_name()
    );
    Ok(block)
}

fn ensure_before_else(block: &ControlBlock, directive: &str, line: usize) -> eyre::Result<()> {
    eyre::ensure!(
        !block.has_else,
        "line {line}: {directive} follows else in {} opened at line {}",
        block.name(),
        block.opened_at_line
    );
    Ok(())
}

fn ensure_case_branch(blocks: &[ControlBlock], line: usize, text: &str) -> eyre::Result<()> {
    if let Some(block) = blocks.last() {
        eyre::ensure!(
            !matches!(block.kind, BlockKind::Case { has_when: false }),
            "line {line}: {text} precedes the first when in case opened at line {}",
            block.opened_at_line
        );
    }
    Ok(())
}

fn flush_text(template: &mut ScannedTemplate, line: usize, raw: &mut String) {
    if !raw.is_empty() {
        template
            .instructions
            .push((line, Instruction::Text(take(raw))));
    }
}

fn parse_condition(source: &str, line: usize) -> eyre::Result<Condition> {
    Condition::parse(source).map_err(|error| eyre::eyre!("line {line}: {error}"))
}

fn parse_directive(line: &str, line_number: usize) -> eyre::Result<Directive<'_>> {
    let body = line
        .strip_prefix("{%")
        .and_then(|line| line.strip_suffix("%}"))
        .ok_or_else(|| eyre::eyre!("line {line_number}: malformed template directive"))?
        .trim();
    let parts: Vec<&str> = body.split_whitespace().collect();
    match parts.as_slice() {
        ["json_patch"] => Ok(Directive::JsonPatch),
        ["line_endings", "crlf"] => Ok(Directive::Crlf),
        ["no_final_newline"] => Ok(Directive::NoFinalNewline),
        ["project_file_encoding", "base64"] => Ok(Directive::Base64Output),
        [kind @ ("project_file_if" | "project_file_unless"), ..] => {
            let expression = body[kind.len()..].trim();
            Ok(Directive::ProjectFile(ProjectFileDirective {
                expression: parse_condition(expression, line_number)?,
                unless: *kind == "project_file_unless",
                output: None,
            }))
        }
        [
            kind @ ("project_file_path_if" | "project_file_path_unless"),
            ..,
        ] => {
            let arguments = body[kind.len()..].trim();
            let (index, quote) = arguments
                .char_indices()
                .find(|(_, ch)| matches!(ch, '\'' | '"'))
                .ok_or_else(|| {
                    eyre::eyre!(
                        "line {line_number}: file path directive requires a quoted output path"
                    )
                })?;
            let condition = &arguments[..index];
            eyre::ensure!(
                condition.ends_with(char::is_whitespace),
                "line {line_number}: separate the condition and quoted output path"
            );
            let expression = condition.trim_end();
            let condition = parse_condition(expression, line_number)?;
            let path = arguments[index + 1..]
                .strip_suffix(quote)
                .filter(|path| !path.contains(quote))
                .ok_or_else(|| {
                    eyre::eyre!("line {line_number}: expected one quoted output path")
                })?;
            super::core_inputs::validate_output_path(path)?;
            Ok(Directive::ProjectFile(ProjectFileDirective {
                expression: condition,
                unless: *kind == "project_file_path_unless",
                output: Some(path.to_owned()),
            }))
        }
        [kind @ ("issue" | "pr" | "discussion"), number] => Ok(Directive::Reference(
            super::source_reference::SourceReference::parse(kind, None, number)?,
        )),
        [kind @ ("issue" | "pr" | "discussion"), scope, number] => Ok(Directive::Reference(
            super::source_reference::SourceReference::parse(kind, Some(scope), number)?,
        )),
        [kind @ ("if" | "elsif"), ..] => {
            let condition = parse_condition(body[kind.len()..].trim(), line_number)?;
            Ok(if *kind == "if" {
                Directive::If(condition)
            } else {
                Directive::Elsif(condition)
            })
        }
        ["else"] => Ok(Directive::Else),
        ["endif"] => Ok(Directive::Endif),
        ["case", selector] => {
            eyre::ensure!(
                is_field_path(selector),
                "line {line_number}: case selector '{selector}' must be a field path"
            );
            Ok(Directive::Case(selector))
        }
        ["endcase"] => Ok(Directive::Endcase),
        ["when", ..] => Ok(Directive::When(parse_when_values(
            body.strip_prefix("when")
                .ok_or_else(|| eyre::eyre!("line {line_number}: when directive prefix is missing"))?
                .trim(),
            line_number,
        )?)),
        _ => {
            eyre::bail!("line {line_number}: unsupported template directive: {body}");
        }
    }
}

pub(super) fn contains_directive(text: &str) -> bool {
    text.contains(INTERPOLATION_PREFIX)
        || text.trim_start_matches('\u{feff}').lines().any(|line| {
            let line = line.trim_start();
            line.starts_with("{%") || line.starts_with("\\{%")
        })
}

pub(super) fn is_file_header(line: &str) -> bool {
    is_project_file_directive(line)
        || line
            .strip_prefix("{%")
            .and_then(|body| body.split_whitespace().next())
            == Some("project_file_encoding")
}

pub(super) fn is_project_file_directive(line: &str) -> bool {
    line.strip_prefix("{%")
        .and_then(|body| body.split_whitespace().next())
        .is_some_and(|name| {
            matches!(
                name,
                "project_file_if"
                    | "project_file_unless"
                    | "project_file_path_if"
                    | "project_file_path_unless"
            )
        })
}

pub(super) fn project_file_directive(
    line: &str,
    line_number: usize,
) -> eyre::Result<ProjectFileDirective> {
    match parse_directive(line.trim_end(), line_number)? {
        Directive::ProjectFile(directive) => Ok(directive),
        _ => Err(eyre::eyre!(
            "line {line_number}: expected a project file directive"
        )),
    }
}

fn parse_when_values(mut input: &str, line: usize) -> eyre::Result<Vec<&str>> {
    let mut values = Vec::new();
    loop {
        let quote = input
            .as_bytes()
            .first()
            .copied()
            .filter(|quote| matches!(quote, b'\'' | b'"'))
            .ok_or_else(|| eyre::eyre!("line {line}: when requires quoted string literals"))?;
        let closing = input[1..]
            .bytes()
            .position(|byte| byte == quote)
            .ok_or_else(|| eyre::eyre!("line {line}: unterminated when string literal"))?
            + 1;
        eyre::ensure!(
            !input[1..closing].contains('\\'),
            "line {line}: escaped when string literals are not supported"
        );
        values.push(&input[1..closing]);
        input = input[closing + 1..].trim_start();
        if input.is_empty() {
            return Ok(values);
        }
        input = if let Some(rest) = input.strip_prefix(',') {
            rest.trim_start()
        } else if let Some(rest) = input.strip_prefix("or") {
            eyre::ensure!(
                rest.starts_with(char::is_whitespace),
                "line {line}: when alternatives must be separated by comma or 'or'"
            );
            rest.trim_start()
        } else {
            eyre::bail!("line {line}: when alternatives must be separated by comma or 'or'");
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_boolean_alternatives_record_every_operand_at_its_source_line() {
        let source = "{% if features.a or targets.old or features.b %}\nfirst();\n{% elsif features.b or features.c %}\nsecond();\n{% endif %}\n";
        let ScannedSource::Template(template) = scan(source).unwrap() else {
            panic!("alternatives should be projected");
        };
        assert_eq!(
            template.referenced_conditions,
            BTreeMap::from([
                ("features.a".to_owned(), 1),
                ("targets.old".to_owned(), 1),
                ("features.b".to_owned(), 1),
                ("features.c".to_owned(), 3)
            ])
        );
    }

    #[test]
    fn bounded_conjunctions_record_every_operand_even_when_short_circuited() {
        let source = "{% if features.a and targets.old and features.b %}\nfirst();\n{% elsif features.b and features.c %}\nsecond();\n{% endif %}\n";
        let ScannedSource::Template(template) = scan(source).unwrap() else {
            panic!("conjunctions should be projected");
        };
        assert_eq!(
            template.referenced_conditions,
            BTreeMap::from([
                ("features.a".to_owned(), 1),
                ("targets.old".to_owned(), 1),
                ("features.b".to_owned(), 1),
                ("features.c".to_owned(), 3),
            ])
        );

        let allowed = vec!["features.a"; 32].join(" and ");
        assert!(scan(&format!("{{% if {allowed} %}}\n{{% endif %}}\n")).is_ok());
        let refused = vec!["features.a"; 33].join(" and ");
        assert!(scan(&format!("{{% if {refused} %}}\n{{% endif %}}\n")).is_err());
    }

    #[test]
    fn boolean_alternatives_reject_other_expressions_and_unbounded_input() {
        for expression in [
            "",
            "or features.a",
            "features.a or",
            "features.a and and features.b",
            "features.a and true",
            "features.a || features.b",
            "features.a or true",
            "features.a or features.typo.more",
            "(features.a) or features.b",
            "features.a or or features.b",
        ] {
            for directive in ["if", "elsif"] {
                let prefix = if directive == "elsif" {
                    "{% if features.a %}\n"
                } else {
                    "before\n"
                };
                let error = scan(&format!("{prefix}{{% {directive} {expression} %}}\n"))
                    .unwrap_err()
                    .to_string();
                assert!(error.contains("line 2:"), "{expression}: {error}");
            }
        }
        let allowed = vec!["features.a"; 32].join(" or ");
        assert!(scan(&format!("{{% if {allowed} %}}\n{{% endif %}}\n")).is_ok());
        let refused = vec!["features.a"; 33].join(" or ");
        assert!(scan(&format!("{{% if {refused} %}}\n{{% endif %}}\n")).is_err());
    }

    #[test]
    fn directive_free_java_is_an_exact_identity_even_with_braces() {
        let source = "String[][] cases = {{\"cli.rs\", \"rust\"}};\r\nString text = \"{% if features.nope %}\";\r\n";
        assert_eq!(scan(source).unwrap(), ScannedSource::Identity(source));
    }

    #[test]
    fn nested_control_lines_leave_java_as_opaque_chunks() {
        let source = "before\r\n{% if features.touch_display %}\r\nint[][] values = {{1, 2}};\r\n{% if targets.v1_19_2 %}\r\nold();\r\n{% elsif targets.v26_1_2 %}\r\nnewer();\r\n{% else %}\r\nother();\r\n{% endif %}\r\n{% endif %}\r\nafter\r\n";
        let ScannedSource::Template(template) = scan(source).unwrap() else {
            panic!("control lines should create a template");
        };
        assert!(template.instructions.iter().any(|(_, instruction)| {
            matches!(instruction, Instruction::Text(text) if text.contains("{{1, 2}}"))
        }));
        assert!(
            matches!(&template.instructions[0].1, Instruction::Text(text) if text == "before\r\n")
        );
        assert!(
            matches!(&template.instructions.last().unwrap().1, Instruction::Text(text) if text == "after\r\n")
        );
        assert_eq!(template.referenced_conditions.len(), 3);
        assert!(
            template
                .instructions
                .iter()
                .any(|(_, instruction)| matches!(instruction, Instruction::Elsif(_)))
        );
    }

    #[test]
    fn escaped_full_line_directive_is_literal_java_text() {
        let ScannedSource::Template(template) = scan("\\{% if features.example %}\n").unwrap()
        else {
            panic!("escaped line should be projected");
        };
        assert_eq!(
            template.instructions,
            [(
                1,
                Instruction::Text("{% if features.example %}\n".to_owned())
            )]
        );
        assert!(template.referenced_conditions.is_empty());
    }

    #[test]
    fn grouped_string_cases_track_selectors_and_keep_literal_java_opaque() {
        let source = "{% case minecraft_version %}\r\n    {% when \"1.19.2\", \"1.19.4\" or '1.20' %}\r\nint[][] a = {{1, 2}};\r\n{% if features.enabled %}\r\n{% case preset %}\r\n{% when 'dev' %}\r\ndev();\r\n{% else %}\r\nrelease();\r\n{% endcase %}\r\n{% endif %}\r\n{% else %}\r\nmodern();\r\n{% endcase %}\r\n";
        let ScannedSource::Template(template) = scan(source).unwrap() else {
            panic!("case directives should create a template");
        };
        let selectors: Vec<_> = template
            .instructions
            .iter()
            .filter_map(|(line, instruction)| {
                if let Instruction::Case(selector) = instruction {
                    Some((*line, selector.as_str()))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(selectors, [(1, "minecraft_version"), (5, "preset")]);
        assert_eq!(
            template.referenced_conditions,
            BTreeMap::from([("features.enabled".to_owned(), 4)])
        );
        assert!(template.instructions.iter().any(|(_, instruction)| {
            matches!(instruction, Instruction::When(values) if values == &["1.19.2", "1.19.4", "1.20"])
        }));
        assert!(template.instructions.iter().any(|(_, instruction)| {
            matches!(instruction, Instruction::Text(text) if text.contains("{{1, 2}}"))
        }));
    }

    #[test]
    fn case_selectors_use_field_path_syntax() {
        for selector in [
            "minecraft_version",
            "mod_version",
            "projection.mod_version",
            "future_field",
            "features.enabled",
        ] {
            assert!(
                scan(&format!(
                    "{{% case {selector} %}}\n{{% when 'value' %}}\n{{% endcase %}}\n"
                ))
                .is_ok()
            );
        }
        for selector in ["'literal'", "42", "projection..name", "bad-field"] {
            let error = scan(&format!("before\n{{% case {selector} %}}\n"))
                .unwrap_err()
                .to_string();
            assert!(error.contains("line 2: case selector"), "{error}");
        }
    }

    #[test]
    fn rejects_case_nesting_and_branch_errors_at_original_lines() {
        for (source, line, detail) in [
            ("{% when 'a' %}\n", 1, "no matching case"),
            ("{% endcase %}\n", 1, "no matching case"),
            (
                "{% case minecraft_version %}\n{% when 'a' %}\n{% endif %}\n",
                3,
                "expected endcase",
            ),
            ("{% if features.a %}\n{% endcase %}\n", 2, "expected endif"),
            (
                "{% case preset %}\n{% when 'a' %}\n{% elsif features.a %}\n",
                3,
                "expected endcase",
            ),
            ("{% if features.a %}\n{% when 'a' %}\n", 2, "expected endif"),
            (
                "{% case preset %}\n{% when 'a' %}\n{% else %}\n{% when 'b' %}\n",
                4,
                "follows else",
            ),
            (
                "{% case preset %}\n{% when 'a' %}\n{% else %}\n{% else %}\n",
                4,
                "follows else",
            ),
            (
                "{% case preset %}\n{% when 'a' %}\n",
                1,
                "no matching endcase",
            ),
            (
                "{% case preset %}\nbefore_when();\n",
                2,
                "precedes the first when",
            ),
            (
                "{% case preset %}\n{% if features.a %}\n",
                2,
                "precedes the first when",
            ),
            (
                "{% case preset %}\n{% else %}\n",
                2,
                "precedes the first when",
            ),
            (
                "{% case preset %}\n{% endcase %}\n",
                2,
                "precedes the first when",
            ),
        ] {
            let error = scan(source).unwrap_err().to_string();
            assert!(error.contains(&format!("line {line}:")), "{error}");
            assert!(error.contains(detail), "{error}");
        }
    }

    #[test]
    fn rejects_nonliteral_or_malformed_when_alternatives_with_source_lines() {
        for values in [
            "",
            "42",
            "true",
            "minecraft_version",
            "'a' 'b'",
            "'a',",
            "'a' or",
            "'a' or'b'",
            "'a',, 'b'",
            "'unterminated",
            "'a\\b'",
        ] {
            let error = scan(&format!("{{% case preset %}}\n{{% when {values} %}}\n"))
                .unwrap_err()
                .to_string();
            assert!(
                error.contains("line 2:"),
                "wrong source line for {values}: {error}"
            );
        }
    }

    #[test]
    fn rejects_bad_nesting_and_unknown_directives_with_line_numbers() {
        for (source, expected) in [
            ("a\n{% else %}\n", "line 2"),
            (
                "{% if features.a %}\n{% else %}\n{% elsif features.b %}\n",
                "line 3",
            ),
            ("{% if features.a %}\n", "line 1"),
            ("{% include 'other.java' %}\n", "line 1"),
            ("{% if features.a %}\n{% endif %}\n{% endif %}\n", "line 3"),
        ] {
            assert!(scan(source).unwrap_err().to_string().contains(expected));
        }
    }

    #[test]
    fn rejects_expressions_and_ambiguous_names() {
        for source in [
            "{% if minecraft_version > '1.19.2' %}",
            "{% if features.packet-send %}",
            "{% if features.missing.value %}",
            "{% if targets.1_19_2 %}",
        ] {
            assert!(scan(source).is_err(), "unexpectedly accepted {source}");
        }
    }
}
