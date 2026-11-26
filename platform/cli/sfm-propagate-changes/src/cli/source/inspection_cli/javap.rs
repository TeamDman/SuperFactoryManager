use super::CancellationToken;
use super::ClassEntry;
use super::ClassEvidence;
use super::Result;
use super::is_class_entry;
use super::sha256;
use eyre::Context as _;
use eyre::ensure;
use regex::Regex;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

type Members = BTreeMap<String, Vec<u8>>;
type Views = (String, String);

#[tracing::instrument(skip_all, fields(javap = %tool.display()))]
pub(super) fn capture(
    tool: &Path,
    old_hash: &str,
    new_hash: &str,
    old: &Members,
    new: &Members,
    cancellation: &CancellationToken,
) -> Result<ClassEvidence> {
    let paths: BTreeSet<&String> = old
        .keys()
        .chain(new.keys())
        .filter(|p| is_class_entry(p) && old.get(*p) != new.get(*p))
        .collect();
    let cp = Regex::new(r"#\d+")?;
    let (a, b) = rayon::join(
        || disassemble(tool, &paths, old, &cp, cancellation),
        || disassemble(tool, &paths, new, &cp, cancellation),
    );
    let (mut a, mut b) = (a?, b?);
    let mut classes = Vec::with_capacity(paths.len());
    for path in paths {
        let (mut before, mut debug_before) = a.remove(path).unwrap_or_default();
        let (mut after, mut debug_after) = b.remove(path).unwrap_or_default();
        let status = if !old.contains_key(path) {
            "added"
        } else if !new.contains_key(path) {
            "deleted"
        } else if before != after {
            "representation"
        } else if debug_before != debug_after {
            "debug-view"
        } else {
            "unrepresented-bytes"
        };
        let digest = |members: &Members| {
            members
                .get(path)
                .map(|v| sha256(v).trim_start_matches("sha256:").to_owned())
                .unwrap_or_default()
        };
        // Exact member bytes remain available. Equal printed views have an explicit
        // Explorer representation, so retain the differing views just once per side.
        if before == after {
            before.clear();
            after.clear();
        }
        if debug_before == debug_after {
            debug_before.clear();
            debug_after.clear();
        }
        classes.push(ClassEntry {
            path: path.clone(),
            status: status.into(),
            added: 0,
            removed: 0,
            before,
            after,
            debug_before,
            debug_after,
            before_sha256: digest(old),
            after_sha256: digest(new),
        });
    }
    Ok(ClassEvidence {
        schema: "sfm:jar-class-evidence@1".into(),
        projection: "inspection".into(),
        baseline_sha256: old_hash.into(),
        candidate_sha256: new_hash.into(),
        tool: format!("{} -c -p -s -l", tool.display()),
        classes,
    })
}

fn disassemble(
    tool: &Path,
    paths: &BTreeSet<&String>,
    side: &Members,
    cp: &Regex,
    cancellation: &CancellationToken,
) -> Result<BTreeMap<String, Views>> {
    let files = paths
        .iter()
        .filter_map(|p| side.get(*p).map(|bytes| (*p, bytes)))
        .collect::<Vec<_>>();
    let dir = tempfile::tempdir()?;
    let mut views = BTreeMap::new();
    let mut retained = 0;
    for batch in files.chunks(60) {
        cancellation.bail_if_cancelled()?;
        let mut cmd = Command::new(tool);
        cmd.args([
            "-J-Xmx512m",
            "-J-XX:ActiveProcessorCount=2",
            "-J-Dfile.encoding=UTF-8",
            "-c",
            "-p",
            "-s",
            "-l",
        ]);
        // Pass the admitted bytes, using short private names independent of archive paths.
        for (index, (_, bytes)) in batch.iter().enumerate() {
            let path = dir.path().join(format!("{index}.class"));
            fs::write(&path, bytes)?;
            cmd.arg(path);
        }
        let output = super::run_jdk(&mut cmd, cancellation, Duration::from_secs(90))?;
        let text = std::str::from_utf8(&output).wrap_err("javap did not emit UTF-8")?;
        let mut classes = text.split_inclusive('\n').peekable();
        for (name, _) in batch {
            let mut view = String::new();
            let mut complete = false;
            for line in classes.by_ref() {
                view.push_str(line);
                if line.trim_end() == "}" {
                    complete = true;
                    break;
                }
            }
            ensure!(complete, "Incomplete javap class view for {name}");
            retained += view.len();
            ensure!(retained <= 64 * 1024 * 1024, "Class views exceed 64 MiB");
            views.insert((*name).clone(), split_views(&view, cp));
        }
        ensure!(
            classes.all(|line| line.trim().is_empty()),
            "Unexpected extra javap class output"
        );
    }
    Ok(views)
}

fn split_views(text: &str, cp: &Regex) -> Views {
    let mut main = String::new();
    let mut debug = String::new();
    let mut in_debug = false;
    for line in text.trim().lines() {
        let trimmed = line.trim_start();
        if matches!(
            trimmed,
            "LineNumberTable:" | "LocalVariableTable:" | "LocalVariableTypeTable:"
        ) {
            in_debug = true;
        } else if line.trim().is_empty()
            || line == "}"
            || line
                .strip_prefix("  ")
                .is_some_and(|s| s.starts_with(|c: char| !c.is_whitespace()))
        {
            in_debug = false;
        }
        let target = if in_debug { &mut debug } else { &mut main };
        if trimmed.split_once(':').is_some_and(|(offset, rest)| {
            !offset.is_empty()
                && offset.bytes().all(|b| b.is_ascii_digit())
                && !rest.trim().is_empty()
        }) {
            let (operand, comment) = line.split_at(line.find("//").unwrap_or(line.len()));
            target.push_str(&cp.replace_all(operand, "#CP"));
            target.push_str(comment);
        } else {
            target.push_str(line);
        }
        target.push('\n');
    }
    (main, debug)
}
