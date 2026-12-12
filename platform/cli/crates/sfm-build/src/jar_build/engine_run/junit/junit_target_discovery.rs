//! Static pre-filtering of `JUnit` test classes from `src/test/java` for `--filter` runs.
//!
//! Passing explicit `DiscoverySelectors.selectClass(...)` entries to `SfmJUnitRunner`
//! avoids classloading hundreds of unrelated Minecraft/Forge test classes when the user
//! asks for a filtered subset. `SfmJUnitRunner` still applies the exact `PostDiscoveryFilter`
//! and falls back to full classpath-root scanning if zero tests are discovered.

use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use walkdir::WalkDir;

struct ScannedTestSource {
    fqcn: String,
    simple_name: String,
    extends_simple: Option<String>,
    has_compiled_class: bool,
    direct_match: bool,
}

pub(super) fn resolve_targeted_junit_classes(
    test_source_root: &Path,
    test_classes_dir: &Path,
    filter: &str,
) -> Vec<String> {
    let needle = filter.trim().to_ascii_lowercase();
    if needle.is_empty() || !test_source_root.is_dir() || !test_classes_dir.is_dir() {
        return Vec::new();
    }

    let java_files: Vec<PathBuf> = WalkDir::new(test_source_root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_type().is_file()
                && entry
                    .path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("java"))
        })
        .map(walkdir::DirEntry::into_path)
        .collect();

    if java_files.is_empty() {
        return Vec::new();
    }

    let scanned: Vec<ScannedTestSource> = java_files
        .par_iter()
        .filter_map(|path| scan_test_source(test_source_root, test_classes_dir, path, &needle))
        .collect();

    let total_compiled = scanned
        .iter()
        .filter(|entry| entry.has_compiled_class)
        .count();
    if total_compiled == 0 {
        return Vec::new();
    }

    let mut matched_simple_names: HashSet<String> = scanned
        .iter()
        .filter(|entry| entry.direct_match)
        .map(|entry| entry.simple_name.clone())
        .collect();

    // Propagate matches down single-hop or multi-hop `extends` chains so subclasses
    // inheriting a matching test method or base class name are always selected.
    let mut subclasses: HashMap<&str, Vec<&ScannedTestSource>> = HashMap::new();
    for entry in &scanned {
        if let Some(super_name) = entry.extends_simple.as_deref() {
            subclasses.entry(super_name).or_default().push(entry);
        }
    }
    let mut frontier: Vec<String> = matched_simple_names.iter().cloned().collect();
    let mut matched_fqcns: HashSet<String> = scanned
        .iter()
        .filter(|entry| entry.direct_match && entry.has_compiled_class)
        .map(|entry| entry.fqcn.clone())
        .collect();
    while let Some(name) = frontier.pop() {
        if let Some(children) = subclasses.get(name.as_str()) {
            for child in children {
                if child.has_compiled_class {
                    matched_fqcns.insert(child.fqcn.clone());
                }
                if matched_simple_names.insert(child.simple_name.clone()) {
                    frontier.push(child.simple_name.clone());
                }
            }
        }
    }

    if matched_fqcns.is_empty() || matched_fqcns.len() * 2 >= total_compiled {
        return Vec::new();
    }

    let mut selected: Vec<String> = matched_fqcns.into_iter().collect();
    selected.sort();
    selected
}

fn scan_test_source(
    test_source_root: &Path,
    test_classes_dir: &Path,
    java_path: &Path,
    needle: &str,
) -> Option<ScannedTestSource> {
    let relative = java_path.strip_prefix(test_source_root).ok()?;
    let rel_no_ext = relative.with_extension("");
    let fqcn = rel_no_ext
        .components()
        .filter_map(|component| component.as_os_str().to_str())
        .collect::<Vec<_>>()
        .join(".");
    if fqcn.is_empty() {
        return None;
    }
    let simple_name = fqcn.rsplit('.').next().unwrap_or(&fqcn).to_owned();
    let compiled_class = test_classes_dir.join(relative.with_extension("class"));
    let has_compiled_class = compiled_class.is_file();

    let Ok(source) = fs::read_to_string(java_path) else {
        return Some(ScannedTestSource {
            fqcn,
            simple_name,
            extends_simple: None,
            has_compiled_class,
            direct_match: true,
        });
    };

    let extends_simple = extract_extends_simple_name(&source, &simple_name);
    let direct_match = source_could_match_filter(&fqcn, &source, needle);
    Some(ScannedTestSource {
        fqcn,
        simple_name,
        extends_simple,
        has_compiled_class,
        direct_match,
    })
}

fn source_could_match_filter(fqcn: &str, source: &str, needle: &str) -> bool {
    let fqcn_lower = fqcn.to_ascii_lowercase();
    if fqcn_lower.contains(needle) {
        return true;
    }

    // Dynamic or custom-named JUnit tests may synthesize display names at runtime.
    if source.contains("@ParameterizedTest")
        || source.contains("@TestFactory")
        || source.contains("@TestTemplate")
    {
        return true;
    }

    // Support `SimpleClass::methodName` legacy filter syntax.
    if let Some((class_part, method_part)) = needle.split_once("::") {
        let class_ok = class_part.is_empty() || fqcn_lower.contains(class_part);
        if !class_ok {
            return false;
        }
        if method_part.is_empty() {
            return true;
        }
        return source.to_ascii_lowercase().contains(method_part);
    }

    // Support JUnit uniqueId or method-with-parens filters like `myTest()` or `[class:Foo]`.
    if needle.contains('[') || needle.contains('/') || needle.contains('(') {
        let stripped = needle.trim_end_matches("()");
        let lower_source = source.to_ascii_lowercase();
        if lower_source.contains(needle)
            || (!stripped.is_empty() && lower_source.contains(stripped))
        {
            return true;
        }
        let tokens: Vec<&str> = needle
            .split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
            .filter(|token| {
                token.len() >= 2
                    && !matches!(
                        *token,
                        "engine" | "junit" | "jupiter" | "class" | "method" | "nested"
                    )
            })
            .collect();
        return !tokens.is_empty()
            && tokens
                .iter()
                .all(|token| fqcn_lower.contains(token) || lower_source.contains(token));
    }

    // Match against declared types, nested classes, `@DisplayName` lines, and method declarations.
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("//")
            || trimmed.starts_with('*')
            || trimmed.starts_with("import ")
            || trimmed.starts_with("package ")
        {
            continue;
        }
        if trimmed.contains("@DisplayName") && trimmed.to_ascii_lowercase().contains(needle) {
            return true;
        }
        if let Some(type_name) = extract_declared_type_name(trimmed)
            && type_name.to_ascii_lowercase().contains(needle)
        {
            return true;
        }
        if let Some(method_name) = extract_declared_method_name(trimmed)
            && method_name.to_ascii_lowercase().contains(needle)
        {
            return true;
        }
    }
    false
}

fn extract_extends_simple_name(source: &str, own_simple_name: &str) -> Option<String> {
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") || trimmed.starts_with('*') {
            continue;
        }
        if !trimmed.contains("class ") || !trimmed.contains(" extends ") {
            continue;
        }
        if !trimmed.contains(own_simple_name) {
            continue;
        }
        let after_extends = trimmed.split_once(" extends ")?.1.trim_start();
        let raw_super = after_extends
            .split(|character: char| {
                character.is_ascii_whitespace() || matches!(character, '<' | '{' | ',')
            })
            .next()?;
        let simple = raw_super.rsplit('.').next().unwrap_or(raw_super);
        if !simple.is_empty() {
            return Some(simple.to_owned());
        }
    }
    None
}

fn extract_declared_type_name(line: &str) -> Option<&str> {
    for keyword in ["class ", "interface ", "record ", "enum "] {
        if let Some((prefix, rest)) = line.split_once(keyword) {
            if prefix
                .chars()
                .last()
                .is_some_and(|character| !character.is_ascii_whitespace())
            {
                continue;
            }
            let ident = rest
                .trim_start()
                .split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
                .next()?;
            if !ident.is_empty() {
                return Some(ident);
            }
        }
    }
    None
}

fn extract_declared_method_name(line: &str) -> Option<&str> {
    let open_paren = line.find('(')?;
    let before_paren = line[..open_paren].trim_end();
    let ident_start = before_paren
        .rfind(|character: char| !character.is_ascii_alphanumeric() && character != '_')
        .map_or(0, |index| index + 1);
    let ident = &before_paren[ident_start..];
    if ident.is_empty() {
        return None;
    }
    let before_ident = before_paren[..ident_start].trim_end();
    if before_ident.is_empty() {
        return None;
    }
    // Exclude calls like `foo.bar(` or `new Foo(` or control keywords like `if (` / `return (`.
    if before_ident.ends_with('.')
        || before_ident.ends_with("->")
        || before_ident.ends_with("new")
        || before_ident.ends_with('=')
        || before_ident.ends_with('(')
        || before_ident.ends_with(',')
        || before_ident.ends_with("return")
        || matches!(
            ident,
            "if" | "for" | "while" | "switch" | "catch" | "synchronized" | "assert"
        )
    {
        return None;
    }
    Some(ident)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_test_class(
        source_root: &Path,
        classes_dir: &Path,
        relative: &str,
        body: &str,
    ) -> eyre::Result<()> {
        let java_path = source_root.join(relative);
        fs::create_dir_all(java_path.parent().unwrap())?;
        fs::write(&java_path, body)?;
        let class_path = classes_dir.join(Path::new(relative).with_extension("class"));
        fs::create_dir_all(class_path.parent().unwrap())?;
        fs::write(&class_path, b"\xCA\xFE\xBA\xBE")?;
        Ok(())
    }

    #[test]
    fn matches_class_method_nested_display_name_and_subclasses_only() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        let src = dir.path().join("src");
        let classes = dir.path().join("classes");

        write_test_class(
            &src,
            &classes,
            "ca/teamdman/sfm/AlphaTests.java",
            "package ca.teamdman.sfm;\nclass AlphaTests {\n  @Test void closingLastPanel() {}\n}\n",
        )?;
        write_test_class(
            &src,
            &classes,
            "ca/teamdman/sfm/BetaBaseTests.java",
            "package ca.teamdman.sfm;\nabstract class BetaBaseTests {\n  @Test void sharedContract() {}\n}\n",
        )?;
        write_test_class(
            &src,
            &classes,
            "ca/teamdman/sfm/BetaChildTests.java",
            "package ca.teamdman.sfm;\nclass BetaChildTests extends BetaBaseTests {}\n",
        )?;
        write_test_class(
            &src,
            &classes,
            "ca/teamdman/sfm/GammaTests.java",
            "package ca.teamdman.sfm;\nclass GammaTests {\n  @Nested class NestedFocus {\n    @Test void runs() {}\n  }\n}\n",
        )?;
        write_test_class(
            &src,
            &classes,
            "ca/teamdman/sfm/Noise1Tests.java",
            "package ca.teamdman.sfm;\nimport ca.teamdman.sfm.AlphaTests;\nclass Noise1Tests {\n  @Test void other() { var x = new AlphaTests(); }\n}\n",
        )?;
        write_test_class(
            &src,
            &classes,
            "ca/teamdman/sfm/Noise2Tests.java",
            "package ca.teamdman.sfm;\nclass Noise2Tests { @Test void nothing() {} }\n",
        )?;
        write_test_class(
            &src,
            &classes,
            "ca/teamdman/sfm/Noise3Tests.java",
            "package ca.teamdman.sfm;\nclass Noise3Tests { @Test void nothing() {} }\n",
        )?;

        assert_eq!(
            resolve_targeted_junit_classes(&src, &classes, "Alpha"),
            vec!["ca.teamdman.sfm.AlphaTests"]
        );
        assert_eq!(
            resolve_targeted_junit_classes(&src, &classes, "closingLastPanel"),
            vec!["ca.teamdman.sfm.AlphaTests"]
        );
        assert_eq!(
            resolve_targeted_junit_classes(&src, &classes, "AlphaTests::closingLastPanel"),
            vec!["ca.teamdman.sfm.AlphaTests"]
        );
        assert_eq!(
            resolve_targeted_junit_classes(&src, &classes, "sharedContract"),
            vec![
                "ca.teamdman.sfm.BetaBaseTests",
                "ca.teamdman.sfm.BetaChildTests"
            ]
        );
        assert_eq!(
            resolve_targeted_junit_classes(&src, &classes, "NestedFocus"),
            vec!["ca.teamdman.sfm.GammaTests"]
        );
        assert_eq!(
            resolve_targeted_junit_classes(&src, &classes, "NoSuchTestAnywhere"),
            Vec::<String>::new()
        );
        Ok(())
    }
}
