use super::CancellationToken;
use super::CliOutput;
use super::ComparisonInput;
use super::ComparisonRequest;
use super::Facet;
use super::Input;
use super::Path;
use super::PathBuf;
use super::Request;
use super::Result;
use super::args;
use super::ensure;
use super::prepare;
use super::write_workspace;
use crate::source_projection::oracle_compare::ComparisonPolicy;

#[derive(Debug, Facet)]
pub struct InspectionReleaseArgs {
    /// Repository containing the projection catalog.
    #[facet(args::named)]
    pub repo_root: PathBuf,
    /// Baseline projection key, e.g. sfm-4.34.0/mc-1.19.2.
    #[facet(args::named)]
    pub old_projection: String,
    /// Candidate projection key.
    #[facet(args::named)]
    pub new_projection: String,
    /// Published JAR.
    #[facet(args::named)]
    pub old_jar: PathBuf,
    /// Local candidate JAR.
    #[facet(args::named)]
    pub new_jar: PathBuf,
    /// New Explorer workspace JSON file.
    #[facet(args::named)]
    pub output: PathBuf,
    /// Existing evidence for these two artifacts.
    #[facet(default, args::named)]
    pub class_evidence: Option<PathBuf>,
    /// Installed JDK disassembler for changed class files.
    #[facet(default, args::named)]
    pub javap: Option<PathBuf>,
}

pub(super) fn strict_source(label: String, left: ComparisonInput, right: ComparisonInput) -> Input {
    Input::Source {
        label,
        request: ComparisonRequest {
            schema: "sfm:source-comparison-request@1".into(),
            left,
            right,
            policy: ComparisonPolicy {
                allow_generated_banner: false,
                ..Default::default()
            },
        },
    }
}
impl InspectionReleaseArgs {
    pub(in super::super) fn invoke(
        mut self,
        cancellation: &CancellationToken,
        invocation_dir: &Path,
    ) -> Result<CliOutput> {
        let base = crate::paths::InvocationDirectory::new(invocation_dir)?;
        self.repo_root = base.resolve(&self.repo_root)?;
        self.output = base.resolve(&self.output)?;
        ensure!(
            !self.output.try_exists()?,
            "Workspace output already exists: {}",
            self.output.display()
        );
        self.old_jar = base.resolve(&self.old_jar)?;
        self.new_jar = base.resolve(&self.new_jar)?;
        self.javap = self.javap.as_deref().map(|p| base.resolve(p)).transpose()?;
        self.class_evidence = self
            .class_evidence
            .as_deref()
            .map(|p| base.resolve(p))
            .transpose()?;
        ensure!(
            self.class_evidence.is_none() || self.javap.is_none(),
            "Choose one of --class-evidence and --javap"
        );
        let repository = self.repo_root.to_string_lossy().into_owned();
        let label = format!("{} → {}", self.old_projection, self.new_projection);
        let project = |projection| ComparisonInput::Projection {
            repository: repository.clone(),
            projection,
        };
        let request = Request {
            schema: "sfm:explorer-inspection-request@1".into(),
            comparisons: vec![
                Input::Jar {
                    label: format!("Release JAR · {label}"),
                    old: self.old_jar.to_string_lossy().into_owned(),
                    new: self.new_jar.to_string_lossy().into_owned(),
                    class_evidence: self
                        .class_evidence
                        .map(|p| p.to_string_lossy().into_owned()),
                },
                strict_source(
                    format!("Release projection · {label}"),
                    project(self.old_projection),
                    project(self.new_projection),
                ),
            ],
        };
        let workspace = prepare(&request, self.javap.as_deref(), cancellation)?;
        let result = write_workspace(&self.output, &workspace)?;
        ensure!(
            workspace.roots.iter().all(|r| r.error.is_none()),
            "Inspection contains failed comparisons; see {}",
            self.output.display()
        );
        Ok(result)
    }
}
