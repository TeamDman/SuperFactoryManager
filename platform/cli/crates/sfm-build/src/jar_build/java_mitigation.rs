use super::MinecraftToolchainEnvironment;
use std::ffi::OsStr;
use std::ffi::OsString;
use std::iter::from_fn;
use std::process::Command;

pub const IGNORE_UNRECOGNIZED_VM_OPTIONS: &str = "-XX:+IgnoreUnrecognizedVMOptions";
pub const DISABLE_BASE64_INTRINSICS: &str = "-XX:-UseBASE64Intrinsics";
pub const ENABLE_BASE64_INTRINSICS: &str = "-XX:+UseBASE64Intrinsics";

const JAVA_OPTION_VARIABLES: [&str; 3] = ["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS"];

/// Adds the default `Java4Shell` mitigation after the existing JVM options.
pub fn append_java4shell_mitigation_args(
    args: &mut Vec<String>,
    host: Option<&MinecraftToolchainEnvironment>,
) {
    if mitigation_needed(args.iter(), |name| host?.value(name)) {
        if !args.iter().any(|arg| arg == IGNORE_UNRECOGNIZED_VM_OPTIONS) {
            args.push(IGNORE_UNRECOGNIZED_VM_OPTIONS.to_owned());
        }
        args.push(DISABLE_BASE64_INTRINSICS.to_owned());
    }
}

/// Adds the default `Java4Shell` mitigation before other JVM options when possible.
pub fn prepend_java4shell_mitigation_args(
    args: &mut Vec<String>,
    host: Option<&MinecraftToolchainEnvironment>,
) {
    if mitigation_needed(args.iter(), |name| host?.value(name)) {
        let ignore_index = args
            .iter()
            .position(|arg| arg == IGNORE_UNRECOGNIZED_VM_OPTIONS);
        let disable_index = if let Some(index) = ignore_index {
            index + 1
        } else {
            args.insert(0, IGNORE_UNRECOGNIZED_VM_OPTIONS.to_owned());
            1
        };
        args.insert(disable_index, DISABLE_BASE64_INTRINSICS.to_owned());
    }
}

/// Applies the default mitigation before a Java entry point. `existing_args`
/// contains any JVM options the caller still plans to add to the command.
/// Configure the child environment first so only forwarded options count.
pub fn apply_java4shell_mitigation_to_command(
    command: &mut Command,
    existing_args: &[String],
    host: Option<&MinecraftToolchainEnvironment>,
) {
    if mitigation_needed(
        command
            .get_args()
            .filter_map(OsStr::to_str)
            .chain(existing_args.iter().map(String::as_str)),
        |name| match command.get_envs().find(|(key, _)| {
            if cfg!(windows) {
                key.eq_ignore_ascii_case(OsStr::new(name))
            } else {
                *key == name
            }
        }) {
            Some((_, value)) => value.map(OsStr::to_owned),
            None => host?.value(name),
        },
    ) {
        if !command
            .get_args()
            .any(|arg| arg == IGNORE_UNRECOGNIZED_VM_OPTIONS)
        {
            command.arg(IGNORE_UNRECOGNIZED_VM_OPTIONS);
        }
        command.arg(DISABLE_BASE64_INTRINSICS);
    }
}

/// Adds the default mitigation to a JVM options file unless it has an override.
pub fn append_java4shell_mitigation_to_argfile_text(contents: &mut String) {
    let options = java_option_tokens(contents, true);
    let has_ignore = options
        .clone()
        .any(|arg| arg == IGNORE_UNRECOGNIZED_VM_OPTIONS);
    if mitigation_needed(options, |_| None) {
        let newline = if contents.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        if !contents.is_empty() && !contents.ends_with('\n') {
            contents.push_str(newline);
        }
        if !has_ignore {
            contents.push_str(IGNORE_UNRECOGNIZED_VM_OPTIONS);
            contents.push_str(newline);
        }
        contents.push_str(DISABLE_BASE64_INTRINSICS);
        contents.push_str(newline);
    }
}

fn mitigation_needed(
    args: impl Iterator<Item = impl AsRef<str>>,
    ambient_value: impl FnMut(&str) -> Option<OsString>,
) -> bool {
    let ambient_flags = JAVA_OPTION_VARIABLES
        .into_iter()
        .filter_map(ambient_value)
        .filter_map(|value| {
            explicit_base64_option(java_option_tokens(&value.to_string_lossy(), false))
        });
    match explicit_base64_option(
        explicit_base64_option(args)
            .into_iter()
            .chain(ambient_flags),
    ) {
        Some(ENABLE_BASE64_INTRINSICS) => {
            tracing::warn!(
                "Skipped the default Java4Shell (CVE-2026-114938) mitigation {DISABLE_BASE64_INTRINSICS} due to an explicit user {ENABLE_BASE64_INTRINSICS} setting"
            );
            false
        }
        Some(_) => false,
        None => true,
    }
}

fn explicit_base64_option(options: impl Iterator<Item = impl AsRef<str>>) -> Option<&'static str> {
    let mut disabled = None;
    for option in options {
        match option.as_ref() {
            ENABLE_BASE64_INTRINSICS => return Some(ENABLE_BASE64_INTRINSICS),
            DISABLE_BASE64_INTRINSICS => disabled = Some(DISABLE_BASE64_INTRINSICS),
            _ => {}
        }
    }
    disabled
}

fn java_option_tokens(mut input: &str, argfile: bool) -> impl Iterator<Item = String> + Clone {
    from_fn(move || {
        'next_token: loop {
            input = input.trim_start_matches(|ch: char| ch.is_ascii_whitespace());
            if input.is_empty() {
                return None;
            }
            if argfile && input.starts_with('#') {
                input = input.split_once(['\r', '\n']).map_or("", |(_, rest)| rest);
                continue;
            }
            let mut quote = None;
            let mut token = String::new();
            let mut chars = input.char_indices().peekable();
            while let Some((index, ch)) = chars.next() {
                if let Some(delimiter) = quote {
                    if ch == delimiter {
                        quote = None;
                    } else if argfile && ch == '\\' {
                        let (_, escaped) = chars.next()?;
                        if matches!(escaped, '\r' | '\n') {
                            while chars.peek().is_some_and(|(_, ch)| ch.is_ascii_whitespace()) {
                                chars.next();
                            }
                            continue;
                        }
                        token.push(match escaped {
                            'n' => '\n',
                            'r' => '\r',
                            't' => '\t',
                            'f' => '\u{000c}',
                            _ => escaped,
                        });
                    } else {
                        token.push(ch);
                    }
                } else if matches!(ch, '\'' | '"') {
                    quote = Some(ch);
                } else if argfile && ch == '#' {
                    input = &input[index..];
                    continue 'next_token;
                } else if ch.is_ascii_whitespace() {
                    input = &input[index..];
                    return Some(token);
                } else {
                    token.push(ch);
                }
            }
            input = "";
            return quote.is_none().then_some(token);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_and_prepends_the_default_flags_in_order() {
        let mut args = vec!["-Xmx512m".to_owned()];
        append_java4shell_mitigation_args(&mut args, None);
        assert_eq!(
            args,
            [
                "-Xmx512m",
                IGNORE_UNRECOGNIZED_VM_OPTIONS,
                DISABLE_BASE64_INTRINSICS
            ]
        );

        let mut args = vec!["-Xmx512m".to_owned()];
        prepend_java4shell_mitigation_args(&mut args, None);
        assert_eq!(
            args,
            [
                IGNORE_UNRECOGNIZED_VM_OPTIONS,
                DISABLE_BASE64_INTRINSICS,
                "-Xmx512m"
            ]
        );
    }

    #[test]
    fn reuses_an_existing_ignore_flag_without_duplicating_either_flag() {
        for apply in [
            append_java4shell_mitigation_args,
            prepend_java4shell_mitigation_args,
        ] {
            let mut args = vec![
                "-Xmx512m".to_owned(),
                IGNORE_UNRECOGNIZED_VM_OPTIONS.to_owned(),
            ];
            apply(&mut args, None);
            apply(&mut args, None);
            assert_eq!(
                args,
                [
                    "-Xmx512m",
                    IGNORE_UNRECOGNIZED_VM_OPTIONS,
                    DISABLE_BASE64_INTRINSICS
                ]
            );
        }
    }

    #[test]
    fn preserves_either_explicit_jvm_arg() {
        for explicit in [ENABLE_BASE64_INTRINSICS, DISABLE_BASE64_INTRINSICS] {
            let mut args = vec![explicit.to_owned()];
            append_java4shell_mitigation_args(&mut args, None);
            prepend_java4shell_mitigation_args(&mut args, None);
            assert_eq!(args, [explicit]);
        }
    }

    #[test]
    fn preserves_explicit_ambient_options_in_all_three_variables() {
        for name in JAVA_OPTION_VARIABLES {
            for flag in [ENABLE_BASE64_INTRINSICS, DISABLE_BASE64_INTRINSICS] {
                for token in [
                    flag.to_owned(),
                    format!("'{flag}'"),
                    format!("\"{flag}\""),
                    flag.replace("BASE64", "\"BASE64\""),
                ] {
                    let value = format!("\t-Xmx512m {token}\r\n-Dk=v");
                    let mut host = MinecraftToolchainEnvironment::default();
                    host.observe(OsStr::new(name), OsStr::new(&value));
                    let mut args = Vec::new();
                    append_java4shell_mitigation_args(&mut args, Some(&host));
                    prepend_java4shell_mitigation_args(&mut args, Some(&host));
                    assert!(args.is_empty(), "{name}={value:?}");
                }
            }
        }
    }

    #[test]
    fn only_recognizes_complete_ambient_tokens() {
        let mut host = MinecraftToolchainEnvironment::default();
        let value = format!(
            "-Darg={ENABLE_BASE64_INTRINSICS} \"-Darg=hello {ENABLE_BASE64_INTRINSICS} world\" {DISABLE_BASE64_INTRINSICS}=false"
        );
        host.observe(OsStr::new("JAVA_TOOL_OPTIONS"), OsStr::new(&value));
        let mut args = Vec::new();
        append_java4shell_mitigation_args(&mut args, Some(&host));
        assert_eq!(
            args,
            [IGNORE_UNRECOGNIZED_VM_OPTIONS, DISABLE_BASE64_INTRINSICS]
        );
    }

    #[test]
    fn applies_command_options_before_the_entry_point_and_respects_pending_options() {
        let mut command = Command::new("java");
        command.arg(IGNORE_UNRECOGNIZED_VM_OPTIONS);
        apply_java4shell_mitigation_to_command(&mut command, &[], None);
        command.args(["-jar", "tool.jar"]);
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [
                IGNORE_UNRECOGNIZED_VM_OPTIONS,
                DISABLE_BASE64_INTRINSICS,
                "-jar",
                "tool.jar"
            ]
        );

        for flag in [ENABLE_BASE64_INTRINSICS, DISABLE_BASE64_INTRINSICS] {
            let mut command = Command::new("java");
            apply_java4shell_mitigation_to_command(&mut command, &[flag.to_owned()], None);
            assert_eq!(command.get_args().len(), 0);
        }
    }

    #[test]
    fn only_forwarded_environment_options_override_the_command_default() {
        let mut host = MinecraftToolchainEnvironment::default();
        host.observe(
            OsStr::new("JAVA_TOOL_OPTIONS"),
            OsStr::new(DISABLE_BASE64_INTRINSICS),
        );
        let mut command = Command::new("java");
        command.env_remove("JAVA_TOOL_OPTIONS");
        apply_java4shell_mitigation_to_command(&mut command, &[], Some(&host));
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [IGNORE_UNRECOGNIZED_VM_OPTIONS, DISABLE_BASE64_INTRINSICS],
        );

        let mut command = Command::new("java");
        command.env("JDK_JAVA_OPTIONS", ENABLE_BASE64_INTRINSICS);
        apply_java4shell_mitigation_to_command(&mut command, &[], None);
        assert_eq!(command.get_args().len(), 0);
    }

    #[test]
    fn argfile_appends_after_comments_and_preserves_line_endings() {
        let original = format!(
            "  # {ENABLE_BASE64_INTRINSICS}\r\n{DISABLE_BASE64_INTRINSICS}#comment\r\n-Xmx512m # {DISABLE_BASE64_INTRINSICS}"
        );
        let mut contents = original.clone();
        append_java4shell_mitigation_to_argfile_text(&mut contents);
        append_java4shell_mitigation_to_argfile_text(&mut contents);
        assert_eq!(
            contents,
            format!(
                "{original}\r\n{IGNORE_UNRECOGNIZED_VM_OPTIONS}\r\n{DISABLE_BASE64_INTRINSICS}\r\n"
            )
        );

        let mut contents = String::new();
        append_java4shell_mitigation_to_argfile_text(&mut contents);
        assert_eq!(
            contents,
            format!("{IGNORE_UNRECOGNIZED_VM_OPTIONS}\n{DISABLE_BASE64_INTRINSICS}\n")
        );
    }

    #[test]
    fn argfile_respects_override_tokens_and_reuses_existing_ignore_flag() {
        for explicit in [ENABLE_BASE64_INTRINSICS, DISABLE_BASE64_INTRINSICS] {
            let original = format!("-Xmx512m '{explicit}' # keep settings\n");
            let mut contents = original.clone();
            append_java4shell_mitigation_to_argfile_text(&mut contents);
            assert_eq!(contents, original);
        }

        let original = "\"-XX:+UseBASE64\\\n  Intrinsics\"";
        let mut contents = original.to_owned();
        append_java4shell_mitigation_to_argfile_text(&mut contents);
        assert_eq!(contents, original);

        let mut contents = format!("\"{IGNORE_UNRECOGNIZED_VM_OPTIONS}\"\n");
        append_java4shell_mitigation_to_argfile_text(&mut contents);
        assert_eq!(
            contents,
            format!("\"{IGNORE_UNRECOGNIZED_VM_OPTIONS}\"\n{DISABLE_BASE64_INTRINSICS}\n")
        );
    }
}
