use super::game_test_bisect::normalize_sfm_game_test_name;
use super::game_test_bisect::qualify_sfm_game_test_name;

pub(in crate::jar_build::engine) fn extract_sfm_game_test_names(output: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut selected_names = Vec::new();
    for line in output.lines() {
        let content = strip_minecraft_log_prefix(line);
        for marker in ["Discovered SFM game test: ", "Generated SFM game test: "] {
            if let Some(name) = content.split_once(marker).map(|(_, name)| name.trim()) {
                push_unique_string(&mut names, normalize_sfm_game_test_name(name));
            }
        }
        if let Some(name) = content
            .split_once("Selected SFM game test: ")
            .map(|(_, name)| name.trim())
        {
            push_unique_string(&mut selected_names, normalize_sfm_game_test_name(name));
        }
    }
    if selected_names.is_empty() {
        names
    } else {
        selected_names
    }
}

pub(in crate::jar_build::engine) fn extract_failed_gametest_names(output: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_failed_section = false;

    for line in output.lines() {
        let content = strip_minecraft_log_prefix(line);
        if content.contains("required tests failed :(") {
            in_failed_section = true;
            continue;
        }

        if in_failed_section {
            if content.contains("====") {
                break;
            }
            let stripped = content.trim();
            if let Some(name) = stripped.strip_prefix("- ") {
                push_unique_string(&mut names, normalize_sfm_game_test_name(name));
            }
        }
    }

    names
}

fn strip_minecraft_log_prefix(line: &str) -> &str {
    line.rfind("]: ")
        .map_or(line, |index| &line[index + "]: ".len()..])
}

pub(super) fn dedup_strings_preserve_order(input: Vec<String>) -> Vec<String> {
    let mut output = Vec::new();
    for item in input {
        push_unique_string(&mut output, item);
    }
    output
}

fn push_unique_string(items: &mut Vec<String>, item: String) {
    if !item.is_empty() && !items.iter().any(|existing| existing == &item) {
        items.push(item);
    }
}

pub(super) fn format_game_test_list(tests: &[String]) -> String {
    if tests.is_empty() {
        "(none)".to_string()
    } else {
        tests
            .iter()
            .map(|test| qualify_sfm_game_test_name(test))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub(in crate::jar_build::engine::engine_run) fn extract_required_gametest_pass_count(
    output: &str,
) -> Option<usize> {
    extract_number_between(output, "All ", " required tests passed :)")
}

pub(in crate::jar_build::engine::engine_run) fn extract_running_gametest_count(
    output: &str,
) -> Option<usize> {
    extract_number_between(output, "Running all ", " tests")
}

pub(in crate::jar_build::engine::engine_run) fn extract_number_between(
    output: &str,
    prefix: &str,
    suffix: &str,
) -> Option<usize> {
    for (start, _) in output.match_indices(prefix) {
        let after_prefix = &output[start + prefix.len()..];
        let Some(end) = after_prefix.find(suffix) else {
            continue;
        };
        let number = after_prefix[..end].trim();
        if !number.is_empty() && number.chars().all(|character| character.is_ascii_digit()) {
            return number.parse().ok();
        }
    }
    None
}

pub(in crate::jar_build::engine::engine_run) fn take_usize_before<'a>(
    text: &'a str,
    delimiter: &str,
) -> Option<(usize, &'a str)> {
    let end = text.find(delimiter)?;
    let number = text[..end].trim();
    if number.is_empty() || !number.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    Some((number.parse().ok()?, &text[end + delimiter.len()..]))
}

pub(in crate::jar_build::engine::engine_run) fn take_leading_usize(text: &str) -> Option<usize> {
    let end = text
        .char_indices()
        .find_map(|(index, character)| (!character.is_ascii_digit()).then_some(index))
        .unwrap_or(text.len());
    if end == 0 {
        return None;
    }
    text[..end].parse().ok()
}
