use std::num::NonZeroU16;
use std::path::Path;

pub(super) fn is_safe_variant_id(value: &str) -> bool {
    value.split_once('@').is_some_and(|(size, scale)| {
        size.split_once('x').is_some_and(|(width, height)| {
            width.parse::<u16>().is_ok() && height.parse::<u16>().is_ok()
        }) && (scale == "auto" || scale.parse::<NonZeroU16>().is_ok())
    })
}

pub(super) fn game_puppet_preview_artifact_file_name(
    figure_number: u32,
    capture_name: &str,
) -> String {
    format!("figure_{figure_number:02}_{capture_name}.png")
}

pub(super) fn is_safe_terminal_artifact_file_name(value: &str) -> bool {
    Path::new(value).file_name().and_then(|name| name.to_str()) == Some(value)
        && Path::new(value)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("txt"))
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-' | b'.')
        })
}

pub(super) fn game_puppet_preview_terminal_artifact_file_name(
    artifact_name: &str,
    kind: &str,
) -> eyre::Result<String> {
    match kind {
        "terminal-content" => Ok(format!("terminal_{artifact_name}.txt")),
        "push-evidence" => Ok(format!("terminal_{artifact_name}__push-evidence.txt")),
        "terminal-properties" => Ok(format!("terminal_{artifact_name}__properties.txt")),
        _ => {
            eyre::bail!("Unsupported terminal artifact kind {kind}");
        }
    }
}

pub(super) fn is_safe_preview_name(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
}

#[cfg(test)]
mod tests {
    use super::game_puppet_preview_artifact_file_name;
    use super::is_safe_preview_name;

    #[test]
    fn preview_names_are_confined_to_the_artifact_namespace() {
        assert!(is_safe_preview_name("move_1_stack_direct"));
        assert!(is_safe_preview_name("overview-07"));
        assert!(!is_safe_preview_name(""));
        assert!(!is_safe_preview_name("../escape"));
        assert!(!is_safe_preview_name("not a capture"));
        assert!(!is_safe_preview_name("UPPERCASE"));
    }

    #[test]
    fn preview_artifact_file_names_begin_with_the_caption_figure_number() {
        assert_eq!(
            game_puppet_preview_artifact_file_name(1, "overview-00"),
            "figure_01_overview-00.png"
        );
        assert_eq!(
            game_puppet_preview_artifact_file_name(12, "disk-program"),
            "figure_12_disk-program.png"
        );
    }
}
