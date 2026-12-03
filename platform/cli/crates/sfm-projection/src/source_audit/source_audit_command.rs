use super::AuditRules;
use super::AuditWarningReport;
use super::AuditedSourceFile;
use super::BranchSourceAuditReport;
use super::JavaSourceTypeIndex;
use super::SourceAuditReport;
use super::SourceLanguage;
use super::SourceLineCount;
use super::SourceLineLimit;
use super::SourceProblem;
use super::VersionSurfaceAuditReport;
use super::audit_java_font_render_surface_with_index;
use super::audit_version_surfaces;
use crate::branch_targets::BranchQuery;
use crate::branch_targets::WorktreeTarget;
use crate::branch_targets::discover_worktree_targets;
use crate::branch_targets::select_required_worktree_targets;
use crate::paths::AppHome;
use crate::source_projection::catalog_owned_project::CatalogOwnedProject;
use crate::source_projection::catalog_owned_project::collect_catalog_project;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use crate::source_projection::sfm_repo_path::SfmRepoPath;
use crate::terminal_hyperlink::TerminalTextExt;
use crate::terminal_hyperlink::vscode_file_uri_for_path;
use color_eyre::owo_colors::OwoColorize;
use eyre::Context;
use facet_pretty::FacetPretty as _;
use gix::bstr::ByteSlice;
use gix::index::entry::Stage;
use std::collections::BTreeMap;
use std::fs::read_to_string;
use std::io::ErrorKind;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;

const SFM_PRODUCTION_JAVA_PREFIX: &str = "platform/minecraft/src/main/java/ca/teamdman/sfm/";
const SFM_AUDIT_RULES_PATH: &str = "platform/minecraft/sfm.audit_rules";

struct FontAuditSource {
    repo_path: String,
    line_count: SourceLineCount,
    content: String,
}

#[derive(Debug)]
pub struct SourceAuditCommand {
    languages: Vec<SourceLanguage>,
    max_lines: Option<SourceLineLimit>,
    font_render_surface: bool,
}

impl SourceAuditCommand {
    #[must_use]
    pub fn new(
        languages: Vec<SourceLanguage>,
        max_lines: Option<SourceLineLimit>,
        font_render_surface: bool,
    ) -> Self {
        Self {
            languages,
            max_lines,
            font_render_surface,
        }
    }

    fn includes_language(&self, language: SourceLanguage) -> bool {
        self.languages.is_empty() || self.languages.contains(&language)
    }

    /// # Errors
    ///
    /// Returns an error if worktree selection, index loading, source reading, or output writing fails.
    pub fn invoke_branch(
        &self,
        branch: &BranchQuery,
        version_surfaces: bool,
        app_home: &AppHome,
        output: &mut impl Write,
    ) -> eyre::Result<()> {
        let targets = select_required_worktree_targets(branch, app_home)?;
        let worktree_paths = targets
            .iter()
            .map(|target| {
                (
                    target.branch.as_str().to_owned(),
                    target.worktree_path.as_path().to_path_buf(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let mut report = SourceAuditReport::default();

        for target in &targets {
            let branch_report = self.audit_target(target)?;
            report.push_branch(branch_report);
        }

        writeln!(output)?;
        writeln!(output, "Source audit by branch:")?;
        for branch in &report.branches {
            writeln!(output, "  {}", branch.summary_line())?;
        }

        writeln!(output)?;
        writeln!(output, "{}", report.final_summary_line())?;
        emit_audit_warning_summary(&report, &worktree_paths, output)?;

        if version_surfaces {
            let version_targets = include_version_surface_baseline(targets, app_home)?;
            let version_report = audit_version_surfaces(&version_targets)?;
            emit_version_surface_report(&version_report, output)?;
        }

        Ok(())
    }

    /// # Errors
    ///
    /// Returns an error if the project root is relative, catalog ownership cannot be verified,
    /// or auditing or output fails.
    pub fn invoke_catalog_project(
        &self,
        project_root: &Path,
        output: &mut impl Write,
    ) -> eyre::Result<()> {
        eyre::ensure!(
            project_root.is_absolute(),
            "source audit project root must be absolute; resolve relative paths at the invocation boundary"
        );
        let (repo_root, key) = SfmRepoPath::for_projection(project_root)?;
        let project = collect_catalog_project(&repo_root, &repo_root, &key)?.check_current()?;
        let label = format!("project:{key}");
        let report = self.audit_catalog_project(&project, &label)?;
        project.recheck()?;
        let mut summary = SourceAuditReport::default();
        writeln!(output, "{}", report.summary_line())?;
        summary.push_branch(report);
        writeln!(output, "{}", summary.final_summary_line())?;
        emit_audit_warning_summary(
            &summary,
            &BTreeMap::from([(label, project.repo_root().to_path_buf())]),
            output,
        )
    }

    fn audit_catalog_project(
        &self,
        project: &CatalogOwnedProject,
        label: &str,
    ) -> eyre::Result<BranchSourceAuditReport> {
        let mut report = BranchSourceAuditReport::new(label);
        let rules = if self.font_render_surface
            && project.receipt().files.contains_key("sfm.audit_rules")
        {
            Some(
                AuditRules::parse(from_utf8(
                    project.selected_input("sfm.audit_rules")?.output_bytes(),
                )?)
                .map_err(eyre::Report::msg)?,
            )
        } else {
            None
        };
        let mut font_sources = Vec::new();
        for input in project.retained_selected_inputs()? {
            let output = input.output_path();
            let Some(language) = SourceLanguage::from_repo_path(output) else {
                continue;
            };
            if !self.includes_language(language) {
                continue;
            }
            let content = from_utf8(input.output_bytes())?;
            let path = format!("{}/{output}", project.receipt().project_dir);
            let lines = SourceLineCount::from_text(content);
            report.push_file(AuditedSourceFile::new(&path, language, lines));
            if let Some(limit) = self.max_lines
                && limit.is_exceeded_by(lines)
            {
                report.push_problem(SourceProblem::large_file(
                    label, &path, language, lines, limit,
                ));
            }
            if language == SourceLanguage::Java
                && output.starts_with("src/main/java/ca/teamdman/sfm/")
            {
                audit_direct_mod_event_annotations(&mut report, label, &path, lines, content);
            }
            if language == SourceLanguage::Java
                && output.starts_with("src/")
                && output.contains("/java/ca/teamdman/sfm/")
                && rules.is_some()
            {
                font_sources.push(FontAuditSource {
                    repo_path: path,
                    line_count: lines,
                    content: content.to_owned(),
                });
            }
        }
        if let Some(rules) = &rules {
            let types = JavaSourceTypeIndex::build(
                font_sources.iter().map(|source| source.content.as_str()),
            )?;
            for source in font_sources {
                audit_java_font_render_surface_with_index(
                    &mut report,
                    label,
                    &source.repo_path,
                    source.line_count,
                    &source.content,
                    rules,
                    &types,
                )?;
            }
        }
        Ok(report)
    }

    fn audit_target(&self, target: &WorktreeTarget) -> eyre::Result<BranchSourceAuditReport> {
        let branch = target.branch.as_str();
        let worktree_path = target.worktree_path.as_path();
        eyre::ensure!(
            !worktree_path.join(CATALOG_PATH).try_exists()?,
            "branch source audit cannot read a catalog checkout; select --project-root"
        );
        let repo = gix::discover(worktree_path).wrap_err_with(|| {
            format!(
                "Failed to discover git repository at {}",
                worktree_path.display()
            )
        })?;
        let index = repo.index().wrap_err_with(|| {
            format!(
                "Failed to load git index for {branch} at {}",
                worktree_path.display()
            )
        })?;

        let mut report = BranchSourceAuditReport::new(branch);
        let font_rules = self
            .font_render_surface
            .then(|| AuditRules::load(&worktree_path.join(SFM_AUDIT_RULES_PATH)))
            .transpose()?;
        let mut font_audit_sources = Vec::new();
        for entry in index.entries() {
            if entry.stage() != Stage::Unconflicted {
                continue;
            }
            let repo_path = entry.path(&index).to_str_lossy().into_owned();
            let Some(language) = SourceLanguage::from_repo_path(&repo_path) else {
                continue;
            };
            if !self.includes_language(language) {
                continue;
            }

            let fs_path = repo_path_to_filesystem_path(worktree_path, &repo_path);
            let content = match read_to_string(&fs_path) {
                Ok(content) => content,
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    tracing::debug!(path = %fs_path.display(), "skipping tracked source deleted from working tree");
                    continue;
                }
                Err(error) => {
                    return Err(error).wrap_err_with(|| {
                        format!("Failed to read tracked source file {}", fs_path.display())
                    });
                }
            };
            let line_count = SourceLineCount::from_text(&content);
            report.push_file(AuditedSourceFile::new(&repo_path, language, line_count));

            if let Some(max_lines) = self.max_lines
                && max_lines.is_exceeded_by(line_count)
            {
                report.push_problem(SourceProblem::large_file(
                    branch, &repo_path, language, line_count, max_lines,
                ));
            }

            if language == SourceLanguage::Java && repo_path.starts_with(SFM_PRODUCTION_JAVA_PREFIX)
            {
                audit_direct_mod_event_annotations(
                    &mut report,
                    branch,
                    &repo_path,
                    line_count,
                    &content,
                );
            }

            if language == SourceLanguage::Java
                && is_sfm_java_source(&repo_path)
                && font_rules.is_some()
            {
                font_audit_sources.push(FontAuditSource {
                    repo_path,
                    line_count,
                    content,
                });
            }
        }

        if let Some(font_rules) = &font_rules {
            let type_index = JavaSourceTypeIndex::build(
                font_audit_sources
                    .iter()
                    .map(|source| source.content.as_str()),
            )?;
            for source in font_audit_sources {
                audit_java_font_render_surface_with_index(
                    &mut report,
                    branch,
                    &source.repo_path,
                    source.line_count,
                    &source.content,
                    font_rules,
                    &type_index,
                )?;
            }
        }

        Ok(report)
    }
}

fn emit_audit_warning_summary(
    report: &SourceAuditReport,
    worktree_paths: &BTreeMap<String, PathBuf>,
    output: &mut impl Write,
) -> eyre::Result<()> {
    let warning_report = AuditWarningReport::from_warnings(
        report
            .problems()
            .into_iter()
            .map(SourceProblem::audit_warning),
    );
    if warning_report.warning_count == 0 {
        return Ok(());
    }

    writeln!(output)?;
    writeln!(
        output,
        "{} {} warning(s) in {} group(s); showing at most {} location(s) per group.",
        "Audit warnings:".yellow().bold(),
        warning_report.warning_count.to_string().yellow().bold(),
        warning_report.group_count.to_string().cyan(),
        AuditWarningReport::examples_per_group().to_string().cyan(),
    )?;
    for group in warning_report.groups {
        writeln!(output)?;
        let omitted_occurrences = if group.omitted_occurrence_count == 0 {
            String::new()
        } else {
            format!(
                " ({} additional occurrence(s) omitted)",
                group.omitted_occurrence_count.to_string().dimmed()
            )
        };
        writeln!(
            output,
            "{} {} — {} occurrence(s){}",
            "WARN".yellow().bold(),
            group.key.title().yellow().bold(),
            group.occurrence_count.to_string().cyan(),
            omitted_occurrences,
        )?;
        writeln!(output, "{}", group.header().pretty())?;
        for warning in &group.examples {
            writeln!(
                output,
                "  {} {}",
                "at".dimmed(),
                render_warning_location(warning, worktree_paths),
            )?;
            if let Some(call_site) = warning.java_call_site() {
                for line in java_call_frame_lines(call_site) {
                    writeln!(output, "{line}")?;
                }
            } else {
                writeln!(output, "    {}", warning.compact_detail().dimmed())?;
            }
        }
    }
    if warning_report.omitted_group_count != 0 {
        writeln!(output)?;
        writeln!(
            output,
            "{} {} additional warning group(s) omitted.",
            "…".dimmed(),
            warning_report.omitted_group_count.to_string().dimmed(),
        )?;
    }
    Ok(())
}

fn render_warning_location(
    warning: &super::AuditWarning,
    worktree_paths: &BTreeMap<String, PathBuf>,
) -> String {
    let Some(worktree_path) = worktree_paths.get(&warning.location.branch) else {
        return warning.location.to_string().cyan().to_string();
    };
    let source_path = worktree_path.join(&warning.location.path);
    let file_name = source_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(warning.location.path.as_str());
    let uri =
        vscode_file_uri_for_path(&source_path, warning.location.line, warning.location.column);
    let label = file_name.cyan().hyperlink(&uri);
    format!(
        "{label}:{}:{}",
        warning.location.line, warning.location.column
    )
}

fn java_call_frame_lines(call_site: &super::JavaCallSite) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!(
        "    {} {} {{",
        "class".purple().bold(),
        call_site.class_name.cyan().bold(),
    ));
    lines.push(format!("      {} {{", call_site.method_declaration.green()));

    let call_expression_lines = highlighted_call_expression_lines(call_site);
    if let Some((first, rest)) = call_expression_lines.split_first() {
        let prefix = if call_site.method_returns_value {
            format!("{} ", "return".purple().bold())
        } else {
            String::new()
        };
        if let Some((last, middle)) = rest.split_last() {
            lines.push(format!("        {prefix}{first}"));
            lines.extend(middle.iter().map(|line| format!("            {line}")));
            lines.push(format!("            {last};"));
        } else {
            lines.push(format!("        {prefix}{first};"));
        }
    } else {
        lines.push(format!(
            "        {};",
            format!(".{}()", call_site.member).red().bold(),
        ));
    }
    lines.push("      }".to_owned());
    lines.push("    }".to_owned());
    lines
}

fn highlighted_call_expression_lines(call_site: &super::JavaCallSite) -> Vec<String> {
    let needle = if call_site.member == "<init>" {
        "new".to_owned()
    } else {
        format!(".{}", call_site.member)
    };
    let expression = call_site.call_expression.trim();
    let highlighted = expression.rfind(&needle).map_or_else(
        || expression.to_owned(),
        |index| {
            format!(
                "{}{}",
                &expression[..index],
                (&expression[index..]).red().bold(),
            )
        },
    );
    highlighted
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

fn is_sfm_java_source(repo_path: &str) -> bool {
    repo_path.starts_with("platform/minecraft/src/") && repo_path.contains("/java/ca/teamdman/sfm/")
}

fn audit_direct_mod_event_annotations(
    report: &mut BranchSourceAuditReport,
    branch: &str,
    repo_path: &str,
    line_count: SourceLineCount,
    content: &str,
) {
    for (line_index, line) in content.lines().enumerate() {
        let trimmed = line.trim_start();
        let Some(annotation) = direct_mod_event_annotation_name(trimmed) else {
            continue;
        };
        let column = line.len() - trimmed.len() + 1;
        report.push_problem(SourceProblem::direct_mod_event_annotation(
            branch,
            repo_path,
            line_count,
            annotation,
            line_index + 1,
            column,
        ));
    }
}

fn direct_mod_event_annotation_name(line: &str) -> Option<&'static str> {
    let annotation = line.trim_start().strip_prefix('@')?;
    let name = annotation
        .split(|character: char| {
            !(character.is_ascii_alphanumeric() || character == '_' || character == '.')
        })
        .next()?;
    match name.rsplit('.').next()? {
        "EventBusSubscriber" => Some("EventBusSubscriber"),
        "SubscribeEvent" => Some("SubscribeEvent"),
        _ => None,
    }
}

fn include_version_surface_baseline(
    mut targets: Vec<WorktreeTarget>,
    app_home: &AppHome,
) -> eyre::Result<Vec<WorktreeTarget>> {
    if targets
        .iter()
        .any(|target| target.branch.as_str() == "1.19.2")
    {
        return Ok(targets);
    }

    let baseline = discover_worktree_targets(app_home)?
        .into_iter()
        .find(|target| target.branch.as_str() == "1.19.2")
        .ok_or_else(|| eyre::eyre!("Version-surface audit requires the 1.19.2 worktree."))?;
    targets.push(baseline);
    Ok(targets)
}

fn emit_version_surface_report(
    report: &VersionSurfaceAuditReport,
    output: &mut impl Write,
) -> eyre::Result<()> {
    writeln!(output)?;
    writeln!(
        output,
        "Version surface audit: baseline={} branches={} cli-warnings={} java-warnings={}",
        report.baseline_branch,
        report.branches.len(),
        report.cli_warning_count(),
        report.java_warning_count()
    )?;
    for branch in &report.branches {
        writeln!(
            output,
            "  {} cli-warnings={} java-warnings={}",
            branch.branch,
            branch.cli_warning_count(),
            branch.unbounded_java_changes.len()
        )?;
        if !branch.cli_source_matches_baseline {
            writeln!(
                output,
                "  WARN CLI source differs from 1.19.2: branch={}",
                branch.branch
            )?;
        }
        for commit in branch.cli_commits.iter().take(10) {
            writeln!(
                output,
                "  WARN CLI change outside 1.19.2: branch={} commit={} {}",
                branch.branch, commit.id, commit.subject
            )?;
        }
        for change in branch.unbounded_java_changes.iter().take(20) {
            writeln!(
                output,
                "  WARN Java change outside @MCVersionDependentBehaviour: branch={} path={} base={} target={}",
                branch.branch, change.path, change.base_range, change.target_range
            )?;
        }
        let shown_cli_warnings =
            branch.cli_commits.len().min(10) + usize::from(!branch.cli_source_matches_baseline);
        let omitted_cli = branch
            .cli_warning_count()
            .saturating_sub(shown_cli_warnings);
        let omitted_java = branch.unbounded_java_changes.len().saturating_sub(20);
        if omitted_cli > 0 || omitted_java > 0 {
            writeln!(
                output,
                "  ... {omitted_cli} CLI and {omitted_java} Java warnings omitted"
            )?;
        }
    }
    Ok(())
}

fn repo_path_to_filesystem_path(worktree_path: &Path, repo_path: &str) -> PathBuf {
    repo_path
        .split('/')
        .fold(worktree_path.to_path_buf(), |path, component| {
            path.join(component)
        })
}

#[cfg(test)]
mod tests {
    use super::SourceAuditCommand;
    use super::java_call_frame_lines;
    use super::render_warning_location;
    use crate::branch_targets::BranchName;
    use crate::branch_targets::WorktreePath;
    use crate::branch_targets::WorktreeTarget;
    use crate::source_audit::AuditWarning;
    use crate::source_audit::AuditWarningCategory;
    use crate::source_audit::AuditWarningDetail;
    use crate::source_audit::DetectedSourceLocation;
    use crate::source_audit::JavaCallSite;
    use crate::source_audit::SourceLanguage;
    use crate::source_audit::SourceLineLimit;
    use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
    use color_eyre::owo_colors::OwoColorize;
    use eyre::Context;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;
    use std::process::Command;

    fn font_call_site() -> JavaCallSite {
        JavaCallSite {
            class_name: "SFMDrawCanvasModel".to_owned(),
            method_declaration: "public String copyableText(int spaceWidth, int lineHeight)"
                .to_owned(),
            method_returns_value: true,
            receiver_expression: "SFMDrawCanvasSyntaxHighlightingHelper.projectCanvasDocument(...)"
                .to_owned(),
            member: "text".to_owned(),
            call_expression: "SFMDrawCanvasSyntaxHighlightingHelper\n    .projectCanvasDocument(normalizedGlyphs(selectedGlyphs), spaceWidth, lineHeight)\n    .text()".to_owned(),
        }
    }

    #[test]
    fn warning_locations_link_the_filename_without_repeating_the_branch() {
        let warning = AuditWarning {
            category: AuditWarningCategory::AuditRuleViolation,
            location: DetectedSourceLocation::new(
                "1.19.2",
                "platform/minecraft/src/main/java/ca/teamdman/sfm/client/screen/SFMDrawCanvasModel.java",
                278,
                18,
            ),
            language: SourceLanguage::Java,
            detail: AuditWarningDetail::AuditRuleViolation {
                rule: "DENY CALL net.minecraft.client.gui.GuiGraphicsExtractor text *".to_owned(),
                callee: "net.minecraft.client.gui.GuiGraphicsExtractor text *".to_owned(),
                call_site: font_call_site(),
            },
        };
        let worktree_paths = BTreeMap::from([("1.19.2".to_owned(), PathBuf::from("D:/repo"))]);

        let rendered = render_warning_location(&warning, &worktree_paths);

        assert!(rendered.contains("SFMDrawCanvasModel.java"));
        assert!(rendered.contains("\x1b]8;;vscode://file/D:/repo/platform/minecraft/src/main/java/ca/teamdman/sfm/client/screen/SFMDrawCanvasModel.java:278:18\x1b\\"));
        assert!(!rendered.contains("1.19.2"));
        assert!(rendered.ends_with(":278:18"));
    }

    #[test]
    fn java_call_frame_is_java_shaped_and_highlights_the_audited_member() {
        let frame = java_call_frame_lines(&font_call_site()).join("\n");
        let plain = strip_ansi_sgr(&frame);

        assert_eq!(
            plain,
            "    class SFMDrawCanvasModel {\n      public String copyableText(int spaceWidth, int lineHeight) {\n        return SFMDrawCanvasSyntaxHighlightingHelper\n            .projectCanvasDocument(normalizedGlyphs(selectedGlyphs), spaceWidth, lineHeight)\n            .text();\n      }\n    }"
        );
        assert!(frame.contains(&format!("{}", ".text()".red().bold())));
    }

    fn strip_ansi_sgr(value: &str) -> String {
        let mut output = String::new();
        let mut characters = value.chars();
        while let Some(character) = characters.next() {
            if character != '\x1b' {
                output.push(character);
                continue;
            }
            if characters.next() != Some('[') {
                continue;
            }
            for character in characters.by_ref() {
                if character == 'm' {
                    break;
                }
            }
        }
        output
    }

    #[test]
    fn gix_index_scan_audits_tracked_files_and_ignores_untracked_files() -> eyre::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::write(root.join("tracked.rs"), "fn tracked() {}\n")?;
        fs::write(root.join("untracked.rs"), "fn untracked() {}\n")?;
        run_git(root, &["init"])?;
        run_git(root, &["add", "tracked.rs"])?;

        let command = SourceAuditCommand::new(Vec::new(), Some(SourceLineLimit(1)), false);
        let target = WorktreeTarget::from_parts(
            BranchName::from("1.19.2"),
            WorktreePath::from(root.to_path_buf()),
        )?;

        let report = command.audit_target(&target)?;
        let audited_paths = report
            .audited_files
            .iter()
            .map(|file| file.repo_path.as_str())
            .collect::<Vec<_>>();

        assert_eq!(audited_paths, vec!["tracked.rs"]);
        Ok(())
    }

    #[test]
    fn gix_index_scan_skips_tracked_files_deleted_from_the_working_tree() -> eyre::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let deleted_path = root.join("deleted.rs");
        fs::write(&deleted_path, "fn deleted() {}\n")?;
        run_git(root, &["init"])?;
        run_git(root, &["add", "deleted.rs"])?;
        fs::remove_file(deleted_path)?;

        let command = SourceAuditCommand::new(Vec::new(), None, false);
        let target = WorktreeTarget::from_parts(
            BranchName::from("1.19.2"),
            WorktreePath::from(root.to_path_buf()),
        )?;

        let report = command.audit_target(&target)?;
        assert_eq!(report.audited_files.len(), 0);
        Ok(())
    }

    #[test]
    fn source_size_warnings_require_an_explicit_max_lines_option() -> eyre::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::write(root.join("tracked.rs"), "fn first() {}\nfn second() {}\n")?;
        run_git(root, &["init"])?;
        run_git(root, &["add", "tracked.rs"])?;
        let target = WorktreeTarget::from_parts(
            BranchName::from("1.19.2"),
            WorktreePath::from(root.to_path_buf()),
        )?;

        let no_limit_report =
            SourceAuditCommand::new(Vec::new(), None, false).audit_target(&target)?;
        assert_eq!(no_limit_report.problems.len(), 0);

        let limited_report = SourceAuditCommand::new(Vec::new(), Some(SourceLineLimit(1)), false)
            .audit_target(&target)?;
        assert_eq!(limited_report.problems.len(), 1);
        assert!(matches!(
            limited_report.problems[0].audit_warning().detail,
            AuditWarningDetail::SourceFileTooLarge {
                line_count: 2,
                maximum_line_count: 1,
            }
        ));
        Ok(())
    }

    #[test]
    fn reports_direct_mod_event_annotations_but_allows_sfm_wrapper() -> eyre::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let java_path =
            root.join("platform/minecraft/src/main/java/ca/teamdman/sfm/EventHandler.java");
        fs::create_dir_all(
            java_path
                .parent()
                .expect("Java source should have a parent"),
        )?;
        fs::write(
            &java_path,
            r"
            package ca.teamdman.sfm;

            @SFMSubscribeEvent
            class WrappedHandler {}

            @Mod.EventBusSubscriber
            class DirectBusHandler {
                @SubscribeEvent
                void onEvent() {}
            }

            // @SubscribeEvent is not an annotation.
            ",
        )?;
        run_git(root, &["init"])?;
        run_git(root, &["add", "platform"])?;

        let command = SourceAuditCommand::new(Vec::new(), None, false);
        let target = WorktreeTarget::from_parts(
            BranchName::from("1.19.2"),
            WorktreePath::from(root.to_path_buf()),
        )?;

        let report = command.audit_target(&target)?;
        assert_eq!(report.problems.len(), 2);
        let warnings = report
            .problems
            .iter()
            .map(super::super::source_problem::SourceProblem::audit_warning)
            .collect::<Vec<_>>();
        assert!(warnings.iter().any(|warning| matches!(
            &warning.detail,
            AuditWarningDetail::DirectModEventAnnotation { annotation, .. }
                if annotation == "EventBusSubscriber"
        )));
        assert!(warnings.iter().any(|warning| matches!(
            &warning.detail,
            AuditWarningDetail::DirectModEventAnnotation { annotation, .. }
                if annotation == "SubscribeEvent"
        )));
        assert!(warnings.iter().all(|warning| matches!(
            &warning.detail,
            AuditWarningDetail::DirectModEventAnnotation {
                required_replacement,
                ..
            } if required_replacement == "SFMSubscribeEvent"
        )));
        Ok(())
    }

    #[test]
    fn applies_the_shared_rule_file_to_gametest_java_sources() -> eyre::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let rules_path = root.join("platform/minecraft/sfm.audit_rules");
        fs::create_dir_all(rules_path.parent().expect("rules should have a parent"))?;
        fs::write(
            &rules_path,
            "DENY CALL net.minecraft.client.gui.GuiGraphics drawString *\n",
        )?;
        let java_path =
            root.join("platform/minecraft/src/gametest/java/ca/teamdman/sfm/CaptionPuppet.java");
        fs::create_dir_all(java_path.parent().expect("source should have a parent"))?;
        fs::write(
            &java_path,
            r#"
            package ca.teamdman.sfm;
            import net.minecraft.client.gui.GuiGraphics;
            final class CaptionPuppet {
                void capture(GuiGraphics graphics) {
                    graphics.drawString(null, "caption", 0, 0, 0);
                }
            }
            "#,
        )?;
        run_git(root, &["init"])?;
        run_git(root, &["add", "platform"])?;

        let command = SourceAuditCommand::new(Vec::new(), None, true);
        let target = WorktreeTarget::from_parts(
            BranchName::from("1.19.2"),
            WorktreePath::from(root.to_path_buf()),
        )?;

        let report = command.audit_target(&target)?;
        assert_eq!(report.problems.len(), 1);
        let warning = report.problems[0].audit_warning();
        assert!(warning.location.path.ends_with("CaptionPuppet.java"));
        assert!(matches!(
            warning.detail,
            AuditWarningDetail::AuditRuleViolation { callee, .. }
                if callee.contains("GuiGraphics drawString")
        ));
        Ok(())
    }

    fn run_git(cwd: &Path, args: &[&str]) -> eyre::Result<()> {
        let output = Command::new("git")
            .args(args)
            .current_dir(cwd)
            .output()
            .wrap_err_with(|| format!("Failed to run git {}", args.join(" ")))?;
        if !output.status.success() {
            eyre::bail!(
                "git {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(())
    }
    #[test]
    fn direct_catalog_audit_rejects_unresolved_relative_project_path() {
        let command = SourceAuditCommand::new(Vec::new(), None, true);
        let error = command
            .invoke_catalog_project(Path::new("selected-projection"), &mut Vec::new())
            .unwrap_err()
            .to_string();
        assert!(error.contains("project root must be absolute"), "{error}");
    }

    #[test]
    fn catalog_audit_uses_only_current_selected_projection_sources() -> eyre::Result<()> {
        let fixture = Fixture::new_for_target("1.19.2");
        let key = Fixture::key(0, "dev");
        let project = fixture.collect(&key)?.prepare_development()?;
        let legacy = fixture
            .repository()
            .join("platform/minecraft/src/main/java/Legacy.java");
        fs::create_dir_all(legacy.parent().unwrap())?;
        fs::write(&legacy, "class Legacy {}\n".repeat(100))?;
        let command =
            SourceAuditCommand::new(vec![SourceLanguage::Java], Some(SourceLineLimit(1)), true);
        let report = command.audit_catalog_project(&project, "project:proof")?;
        assert_ne!(report.audited_files.len(), 0);
        assert!(report.audited_files.iter().all(|file| {
            file.repo_path
                .starts_with(&format!("{}/", project.receipt().project_dir))
                && !file.repo_path.contains("Legacy.java")
        }));
        assert!(
            report
                .audited_files
                .iter()
                .any(|file| file.repo_path.ends_with("Shared.java"))
        );
        fs::write(
            project.project_root().join("src/main/java/Shared.java"),
            "class Changed {}",
        )?;
        assert!(
            command
                .invoke_catalog_project(project.project_root(), &mut Vec::new())
                .is_err()
        );
        Ok(())
    }
}
