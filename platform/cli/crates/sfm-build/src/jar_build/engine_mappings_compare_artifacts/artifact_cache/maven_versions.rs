use super::version_part::VersionPart;
use std::cmp::Ordering;

pub(in crate::jar_build::engine) fn parse_maven_versions(metadata: &str) -> Vec<String> {
    let mut versions = Vec::new();
    let mut remaining = metadata;

    while let Some(start) = remaining.find("<version>") {
        let after_start = &remaining[start + "<version>".len()..];
        let Some(end) = after_start.find("</version>") else {
            break;
        };
        versions.push(after_start[..end].trim().to_string());
        remaining = &after_start[end + "</version>".len()..];
    }

    versions
}

pub(in crate::jar_build::engine) fn compare_version_text(left: &str, right: &str) -> Ordering {
    let left_parts = split_version_parts(left);
    let right_parts = split_version_parts(right);
    left_parts.cmp(&right_parts)
}

fn split_version_parts(version: &str) -> Vec<VersionPart> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut digit_mode = None;

    for character in version.chars() {
        let is_digit = character.is_ascii_digit();
        if digit_mode.is_some_and(|mode| mode != is_digit) && !current.is_empty() {
            parts.push(VersionPart::from_text(&current));
            current.clear();
        }
        digit_mode = Some(is_digit);
        if character == '.' || character == '-' || character == '_' || character == '+' {
            if !current.is_empty() {
                parts.push(VersionPart::from_text(&current));
                current.clear();
            }
            digit_mode = None;
        } else {
            current.push(character);
        }
    }

    if !current.is_empty() {
        parts.push(VersionPart::from_text(&current));
    }

    parts
}
