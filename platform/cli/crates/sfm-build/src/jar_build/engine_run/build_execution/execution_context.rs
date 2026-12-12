use super::super::process::capture_process::run_command_capture_output;
use super::super::process::capture_process::run_command_capture_output_observing_spawn;
use super::super::process::capture_process::trace_subprocess_bytes;
use super::super::process::capture_process::write_java_tool_console_log;
use crate::cancellation::CancellationToken;
use crate::jar_build::ArtifactId;
use crate::jar_build::build_snapshot_receipt::relative_spelling;
use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::GuardedArtifactReadLock;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::NAMED_JAR_MAIN;
use crate::jar_build::engine::NAMED_JAR_MAX_ARGFILE_BYTES;
use crate::jar_build::engine::NAMED_JAR_MAX_CLASSPATH;
use crate::jar_build::engine::NAMED_JAR_MAX_HELD_BYTES;
use crate::jar_build::engine::NAMED_JAR_TOOL_COORDINATE;
use crate::jar_build::engine::NAMED_JAR_TOOL_HASH;
use crate::jar_build::engine::NamedPackageAdmission;
use crate::jar_build::engine::NamedPackageDiagnosticFile;
use crate::jar_build::engine::NamedPackageHeldFile;
use crate::jar_build::engine::NamedPackageLaunchReceipt;
use crate::jar_build::engine::NodeOutputState;
use crate::jar_build::engine::NodeState;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::OwnedDependencyRemapOutput;
use crate::jar_build::engine::ProjectPackageInputPaths;
use crate::jar_build::engine::RetainedSpecialSourceScratch;
use crate::jar_build::engine::ReviewedSpecialSourceFile;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::SpecialSourceOutput;
use crate::jar_build::engine::acquire_artifact_path_read_lock_cancellable;
use crate::jar_build::engine::canonicalize_lenient;
use crate::jar_build::engine::capture_named_mixin_hash;
use crate::jar_build::engine::capture_named_package_hash;
use crate::jar_build::engine::collect_jars;
use crate::jar_build::engine::create_specialsource_diagnostic_directory;
use crate::jar_build::engine::dedup_paths_preserve_order;
use crate::jar_build::engine::encoded_java_argfile;
use crate::jar_build::engine::fresh_jar_output;
use crate::jar_build::engine::insert_named_jar_pin;
use crate::jar_build::engine::java_tool_argfile_argument;
use crate::jar_build::engine::java_tool_argfile_transport;
use crate::jar_build::engine::java_tool_launch_cwd;
use crate::jar_build::engine::java_tool_option_host;
use crate::jar_build::engine::join_classpath;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::linux_forge_cache;
use crate::jar_build::engine::loader_dev_compile_jar;
use crate::jar_build::engine::project_package_input_paths;
use crate::jar_build::engine::project_package_writer_output;
use crate::jar_build::engine::read_main_class;
use crate::jar_build::engine::read_named_authenticated_file;
use crate::jar_build::engine::refuse_specialsource_jvm_overrides;
use crate::jar_build::engine::remapped_dependency_output_path;
use crate::jar_build::engine::require_named_generated_jar;
use crate::jar_build::engine::require_named_jar_cache_tree;
use crate::jar_build::engine::require_named_jar_invocation;
use crate::jar_build::engine::require_named_jar_output_absent;
use crate::jar_build::engine::require_named_jar_output_path;
use crate::jar_build::engine::require_named_jar_path;
use crate::jar_build::engine::require_named_package_work_tree;
use crate::jar_build::engine::require_named_package_writer_absent;
use crate::jar_build::engine::requires_forge_dependency_deobf;
use crate::jar_build::engine::resolve::Resolver;
use crate::jar_build::engine::resolve_antlr_classpath;
use crate::jar_build::engine::resolve_project_compile_classpath;
use crate::jar_build::engine::selected_project_jar_output;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::specialsource_dependency_arguments;
use crate::jar_build::engine::specialsource_dependency_output_path;
use crate::jar_build::engine::specialsource_path_utf16_units;
use crate::jar_build::engine::write_java_tool_argument_file;
use crate::jar_build::java_mitigation;
use crate::jar_build::java_trust::JavaTrust;
#[cfg(target_os = "linux")]
use crate::jar_build::local_dependency_cache;
#[cfg(target_os = "linux")]
use crate::jar_build::local_dependency_cache::linux::LocalDependencyCache;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::local_dependency_image::LocalDependencyImage;
#[cfg(target_os = "linux")]
use crate::jar_build::nfrt_launch_contract::PreparedNfrtInvocationInput;
use eyre::Context as _;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::io::Write as _;
use std::iter::once;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt as _;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
#[cfg(any(windows, target_os = "linux"))]
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;
use std::time::Instant;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

#[derive(Debug)]
pub(in crate::jar_build::engine) struct ExecutionContext<'a> {
    pub(in crate::jar_build::engine) plan: &'a BuildPlan,
    pub(in crate::jar_build::engine) forbidden_input_roots: Vec<PathBuf>,
    pub(in crate::jar_build::engine) allowed_input_dirs: RwLock<HashSet<PathBuf>>,
    pub(in crate::jar_build::engine) cancellation_token: CancellationToken,
    pub(in crate::jar_build::engine) minecraft_libraries_cache: Mutex<Option<Vec<PathBuf>>>,
    #[cfg(windows)]
    pub(in crate::jar_build::engine) held_forge_dev_jar_path: Mutex<Option<PathBuf>>,
    #[cfg(windows)]
    pub(in crate::jar_build::engine) held_shared_preparation: Mutex<Vec<(String, String, PathBuf)>>,
    // One held, exact SDK image per execution context. Every Forge input
    // authority shares its file handles and independently rechecks membership.
    #[cfg(any(windows, target_os = "linux"))]
    pub(in crate::jar_build::engine) forge_sdk_image: Mutex<Option<Arc<LocalDependencyImage>>>,
    #[cfg(target_os = "linux")]
    pub(in crate::jar_build::engine) linux_forge: Mutex<linux_forge_cache::State>,
    // Exact deobfuscated classpath selected for this build. Its shared leaves
    // are held by execute_project_build through compile and package.
    pub(in crate::jar_build::engine) selected_dependency_remaps: Mutex<Option<Vec<PathBuf>>>,
    // Borrowed only inside the owned NeoForm session's consumer callback.
    pub(in crate::jar_build::engine) held_neoform_compile_jar: Option<&'a Path>,
    // Immutable image profile hit; writable javac caches are not authority.
    pub(in crate::jar_build::engine) immutable_neoform_profile: bool,
    // Require locally recorded input/output integrity before javac reuse.
    pub(in crate::jar_build::engine) verify_compilation_outputs: bool,
    pub(in crate::jar_build::engine) compiler_image_identity: Option<String>,
    #[cfg(target_os = "linux")]
    pub(in crate::jar_build::engine) held_linux_prepared: Option<&'a PreparedNfrtInvocationInput>,
    #[cfg(target_os = "linux")]
    pub(in crate::jar_build::engine) held_linux_dependencies: Option<&'a LocalDependencyCache>,
    #[cfg(any(windows, target_os = "linux"))]
    pub(in crate::jar_build::engine) compiler_image: Option<&'a LocalDependencyImage>,
}

impl<'a> ExecutionContext<'a> {
    pub(in crate::jar_build::engine) fn new(
        plan: &'a BuildPlan,
        cancellation_token: CancellationToken,
    ) -> eyre::Result<Self> {
        cancellation_token.bail_if_cancelled()?;
        if let Some(root) = &plan.derived_cache_root {
            eyre::ensure!(
                plan.cache_owner
                    .as_ref()
                    .is_some_and(|owner| owner.path() == root),
                "Selected native cache root owner was released before execution"
            );
        }
        plan.recheck_named_inputs()?;
        plan.recheck_named_sdk()?;
        let forbidden_input_roots = [
            plan.minecraft_dir.join("build").join("fg_cache"),
            plan.minecraft_dir.join("build").join("classpath"),
            plan.minecraft_dir.join("build").join("classes"),
            plan.minecraft_dir.join("build").join("resources"),
            plan.minecraft_dir.join("build").join("tmp").join("jar"),
        ]
        .into_iter()
        .map(|path| canonicalize_lenient(&path))
        .collect::<eyre::Result<Vec<_>>>()?;

        let context = Self {
            plan,
            forbidden_input_roots,
            allowed_input_dirs: RwLock::new(HashSet::new()),
            cancellation_token,
            minecraft_libraries_cache: Mutex::new(None),
            #[cfg(windows)]
            held_forge_dev_jar_path: Mutex::new(None),
            #[cfg(windows)]
            held_shared_preparation: Mutex::new(Vec::new()),
            #[cfg(any(windows, target_os = "linux"))]
            forge_sdk_image: Mutex::new(None),
            #[cfg(target_os = "linux")]
            linux_forge: Mutex::new(linux_forge_cache::State::default()),
            selected_dependency_remaps: Mutex::new(None),
            held_neoform_compile_jar: None,
            immutable_neoform_profile: false,
            verify_compilation_outputs: false,
            compiler_image_identity: None,
            #[cfg(target_os = "linux")]
            held_linux_prepared: None,
            #[cfg(target_os = "linux")]
            held_linux_dependencies: None,
            #[cfg(any(windows, target_os = "linux"))]
            compiler_image: None,
        };
        #[cfg(target_os = "linux")]
        let mut context = context;
        #[cfg(target_os = "linux")]
        if linux_forge_cache::eligible(plan) {
            eyre::ensure!(
                local_dependency_cache::environment_allows_reuse(&plan.host),
                "Linux Forge cache declines inherited JVM controls"
            );
            let image = context.held_forge_sdk_image()?;
            context.verify_compilation_outputs = true;
            context.compiler_image_identity = Some(format!(
                "sfm:linux_forge_javac@1:{}:{}",
                image.identity(),
                plan.java_trust
                    .for_major(plan.java.major_version)?
                    .as_deref()
                    .map_or_else(|| "jdk-default".to_owned(), JavaTrust::identity)
            ));
        }
        Ok(context)
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub(in crate::jar_build::engine) fn held_forge_sdk_image(
        &self,
    ) -> eyre::Result<Arc<LocalDependencyImage>> {
        let home = self
            .plan
            .java
            .home
            .as_deref()
            .ok_or_else(|| eyre::eyre!("Selected Forge SDK has no home"))?;
        let identity = self
            .plan
            .java
            .execution_identity
            .as_deref()
            .ok_or_else(|| eyre::eyre!("Selected Forge SDK has no execution identity"))?;
        #[cfg(target_os = "linux")]
        let _ = identity; // Invocation path identity remains checked by the plan.
        #[cfg(target_os = "linux")]
        let portable_identity = format!(
            "sfm:linux_forge_sdk@1\nmajor={}\nversion={}\narchive={:?}\n",
            self.plan.java.major_version, self.plan.java.version_output, self.plan.java.pin_sha512
        );
        #[cfg(target_os = "linux")]
        let identity = portable_identity.as_str();
        let mut slot = self
            .forge_sdk_image
            .lock()
            .map_err(|_poisoned| eyre::eyre!("Held Forge SDK image slot poisoned"))?;
        if let Some(image) = slot.as_ref() {
            // Obtaining a retained Linux owner is not a content admission.
            // Linux callers recheck it at producer/consumer effect boundaries.
            #[cfg(windows)]
            image.recheck(&self.cancellation_token)?;
            return Ok(Arc::clone(image));
        }
        let image = Arc::new(LocalDependencyImage::capture_home(
            home,
            identity,
            &self.cancellation_token,
        )?);
        *slot = Some(Arc::clone(&image));
        Ok(image)
    }

    pub(in crate::jar_build::engine) fn bail_if_cancelled(&self) -> eyre::Result<()> {
        self.cancellation_token.bail_if_cancelled()
    }

    fn preparation_read_path(
        &self,
        kind: &str,
        name: &str,
        local: PathBuf,
    ) -> eyre::Result<PathBuf> {
        #[cfg(target_os = "linux")]
        if let Some(path) = self
            .linux_forge
            .lock()
            .map_err(|_poisoned| eyre::eyre!("Linux Forge state poisoned"))?
            .path(kind, name)?
        {
            return Ok(path);
        }
        #[cfg(windows)]
        if let Some(path) = self
            .held_shared_preparation
            .lock()
            .map_err(|_poisoned| eyre::eyre!("Shared preparation hold poisoned"))?
            .iter()
            .find(|(held_kind, held_name, _)| held_kind == kind && held_name == name)
        {
            return Ok(path.2.clone());
        }
        #[cfg(not(windows))]
        let _ = (kind, name);
        Ok(local)
    }

    pub(in crate::jar_build::engine) fn mcp_output_path(
        &self,
        relative: &str,
    ) -> eyre::Result<PathBuf> {
        let name = match relative {
            "patch/joined-patched-sources.jar" => "patched_sources.jar",
            "mergeMappings/output.tsrg" => "merged_mappings.tsrg",
            "rename/output.jar" => "renamed.jar",
            _ => {
                eyre::bail!("Unsupported MCP output role: {relative}");
            }
        };
        let local = self
            .plan
            .cache_dir
            .join("mcp")
            .join(self.plan.minecraft_version.as_str())
            .join("joined")
            .join(relative);
        self.preparation_read_path("mcp", name, local)
    }

    pub(in crate::jar_build::engine) fn forge_mapping_path(
        &self,
        name: &str,
    ) -> eyre::Result<PathBuf> {
        eyre::ensure!(
            matches!(name, "srg_to_official.tsrg" | "official_to_srg.tsrg"),
            "Unsupported Forge mapping role: {name}"
        );
        let local = self
            .plan
            .cache_dir
            .join("forge")
            .join(self.plan.minecraft_version.as_str())
            .join("mappings")
            .join(name);
        self.preparation_read_path("forge", name, local)
    }

    pub(in crate::jar_build::engine) fn recheck_compiler_image(&self) -> eyre::Result<()> {
        #[cfg(target_os = "linux")]
        if linux_forge_cache::eligible(self.plan) {
            eyre::ensure!(
                local_dependency_cache::environment_allows_reuse(&self.plan.host),
                "Linux Forge Java environment changed"
            );
            self.linux_forge
                .lock()
                .map_err(|_poisoned| eyre::eyre!("Linux Forge state poisoned"))?
                .recheck(self)?;
        }
        #[cfg(target_os = "linux")]
        if let Some(prepared) = self.held_linux_prepared {
            prepared.recheck_java_trust()?;
        }
        #[cfg(target_os = "linux")]
        if let Some(cache) = self.held_linux_dependencies {
            cache.recheck(&self.cancellation_token)?;
        }
        #[cfg(any(windows, target_os = "linux"))]
        if let Some(image) = self.compiler_image {
            image.recheck(&self.cancellation_token)?;
        }
        Ok(())
    }

    pub(in crate::jar_build::engine) fn write_node_state(
        &self,
        id: &str,
        inputs: &[&str],
        outputs: &[PathBuf],
        status: &str,
    ) -> eyre::Result<()> {
        self.bail_if_cancelled()?;
        let started = Instant::now();
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "write_node_state",
            id,
            status,
            inputs = inputs.len(),
            outputs = outputs.len()
        )
        .entered();
        let started_at_unix_ms = {
            let _span =
                tracing::debug_span!(target: ENGINE_TRACE_TARGET, "write_node_state_timestamp")
                    .entered();
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_millis())
        };
        let output_states = {
            let _span =
                tracing::debug_span!(target: ENGINE_TRACE_TARGET, "write_node_state_output_states", outputs = outputs.len())
                    .entered();
            let cancellation_token = self.cancellation_token.clone();
            outputs
                .par_iter()
                .map(|path| {
                    cancellation_token.bail_if_cancelled()?;
                    let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
                        "write_node_state_output_state",
                        path = %path.display()
                    )
                    .entered();
                    let exists = path.exists();
                    let content_hash = path
                        .is_file()
                        .then(|| ContentHash::from_path(path, ContentHashAlgorithm::Blake3))
                        .transpose()?;
                    Ok(NodeOutputState {
                        path: path.clone(),
                        exists,
                        content_hash,
                    })
                })
                .collect::<Vec<eyre::Result<_>>>()
                .into_iter()
                .collect::<eyre::Result<Vec<_>>>()?
        };
        self.bail_if_cancelled()?;
        let state = {
            let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "write_node_state_build")
                .entered();
            NodeState {
                schema_version: 1,
                id: id.to_string(),
                status: status.to_string(),
                started_at_unix_ms,
                duration_ms: started.elapsed().as_millis(),
                java_executable: self.plan.java.executable.clone(),
                java_version: self.plan.java.version_output.clone(),
                inputs: inputs.iter().map(|input| (*input).to_string()).collect(),
                outputs: output_states,
            }
        };

        {
            let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
                "write_node_state_create_dir",
                dir = %self.plan.state_dir.display()
            )
            .entered();
            fs::create_dir_all(&self.plan.state_dir)?;
        };
        let state_path = self.plan.state_dir.join(format!("{id}.json"));
        let state_json = {
            let _span =
                tracing::debug_span!(target: ENGINE_TRACE_TARGET, "write_node_state_encode", path = %state_path.display())
                    .entered();
            facet_json::to_string_pretty(&state)?
        };
        {
            let _span =
                tracing::debug_span!(target: ENGINE_TRACE_TARGET, "write_node_state_write", path = %state_path.display())
                    .entered();
            fs::write(&state_path, state_json)
                .wrap_err_with(|| format!("Failed to write {}", state_path.display()))?;
        };
        Ok(())
    }

    pub(in crate::jar_build::engine) fn assert_allowed_input(
        &self,
        path: &Path,
    ) -> eyre::Result<()> {
        if self.forbidden_input_roots.is_empty() {
            return Ok(());
        }
        if let Some(parent) = path.parent()
            && let Ok(metadata) = fs::symlink_metadata(path)
            && is_regular_non_reparse_file(&metadata)
        {
            if self
                .allowed_input_dirs
                .read()
                .is_ok_and(|dirs| dirs.contains(parent))
            {
                return Ok(());
            }
            let canonical_parent = canonicalize_lenient(parent)?;
            for forbidden in &self.forbidden_input_roots {
                if relative_spelling(forbidden, &canonical_parent).is_some() {
                    eyre::bail!(
                        "Clean-slate jar build attempted to read forbidden Gradle output path: {}",
                        path.display()
                    );
                }
            }
            if let Ok(mut dirs) = self.allowed_input_dirs.write() {
                dirs.insert(parent.to_path_buf());
            }
            return Ok(());
        }
        let canonical = canonicalize_lenient(path)?;
        for forbidden in &self.forbidden_input_roots {
            if relative_spelling(forbidden, &canonical).is_some() {
                eyre::bail!(
                    "Clean-slate jar build attempted to read forbidden Gradle output path: {}",
                    path.display()
                );
            }
        }
        Ok(())
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "ArtifactId call sites construct ids inline and this lookup API owns that boundary."
    )]
    pub(in crate::jar_build::engine) fn artifact(
        &self,
        id: ArtifactId,
    ) -> eyre::Result<&ArtifactPlan> {
        self.plan
            .artifacts
            .iter()
            .find(|artifact| artifact.id == id)
            .ok_or_else(|| eyre::eyre!("Resolved plan did not include artifact id {id}"))
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "ArtifactId call sites construct ids inline and this lookup API owns that boundary."
    )]
    pub(in crate::jar_build::engine) fn maybe_artifact(
        &self,
        id: ArtifactId,
    ) -> Option<&ArtifactPlan> {
        self.plan
            .artifacts
            .iter()
            .find(|artifact| artifact.id == id)
    }

    pub(in crate::jar_build::engine) fn run_java_tool(
        &self,
        tool_id: &str,
        jvm_args: &[&str],
        args: &[String],
        work_dir: &Path,
    ) -> eyre::Result<()> {
        self.run_java_tool_with_classpath(tool_id, jvm_args, &[], args, work_dir)
    }

    #[tracing::instrument(level = "info", skip_all, fields(tool_id))]
    fn run_java_tool_with_classpath(
        &self,
        tool_id: &str,
        jvm_args: &[&str],
        extra_classpath: &[PathBuf],
        args: &[String],
        work_dir: &Path,
    ) -> eyre::Result<()> {
        self.run_java_tool_with_classpath_and_scratch(
            tool_id,
            jvm_args,
            extra_classpath,
            args,
            work_dir,
            None,
        )
    }

    #[tracing::instrument(level = "info", skip_all, fields(tool_id))]
    fn run_java_tool_with_classpath_and_scratch(
        &self,
        tool_id: &str,
        jvm_args: &[&str],
        extra_classpath: &[PathBuf],
        args: &[String],
        work_dir: &Path,
        launch_scratch: Option<&RetainedSpecialSourceScratch>,
    ) -> eyre::Result<()> {
        let tool = self.artifact(ArtifactId::from(tool_id))?;
        self.assert_allowed_input(&tool.cache_path)?;
        for path in extra_classpath {
            self.assert_allowed_input(path)?;
        }
        fs::create_dir_all(work_dir)?;
        let main_class = read_main_class(&tool.cache_path)?;
        let classpath_arg = join_classpath(&dedup_paths_preserve_order(
            once(tool.cache_path.clone())
                .chain(extra_classpath.iter().cloned())
                .collect(),
        ));
        let java_argfile = work_dir.join(format!("{tool_id}.java.args"));
        let argfile_contents = write_java_tool_argument_file(
            &java_argfile,
            jvm_args,
            &classpath_arg,
            &main_class,
            args,
            java_tool_option_host(self.plan),
        )?;
        // Retain the original file for inspection. Windows' Java launcher uses
        // a short-path reader even when Java/NIO accepts long output paths.
        // Keep this exact-byte transport owner alive until its child finishes.
        let launch_argfile = java_tool_argfile_transport(argfile_contents.as_bytes())?;
        let started = Instant::now();
        let log_path = work_dir.join("console.log");
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Java tool {tool_id}: start main={main_class} argfile={} log={}",
            java_argfile.display(),
            log_path.display()
        );
        let mut command = Command::new(&self.plan.java.executable);
        self.plan.host.configure_java_process(&mut command);
        let java_trust = self.plan.java_trust.configure_java(
            &mut command,
            false,
            self.plan.java.major_version,
        )?;
        command.arg(java_tool_argfile_argument(launch_argfile.path())?);
        let source_check_started = Instant::now();
        self.plan.recheck_named_inputs()?;
        let source_validation_ms = source_check_started.elapsed().as_millis();
        let sdk_check_started = Instant::now();
        self.plan.recheck_named_sdk()?;
        let sdk_validation_ms = sdk_check_started.elapsed().as_millis();
        command.current_dir(java_tool_launch_cwd(work_dir, launch_scratch)?);
        let child_started = Instant::now();
        let output = run_command_capture_output(&self.cancellation_token, &mut command, tool_id)
            .wrap_err_with(|| {
                format!(
                    "Failed to run Java tool {tool_id} using {}",
                    self.plan.java.executable.display()
                )
            })?;
        JavaTrust::recheck_optional(java_trust.as_deref())?;
        let child_execution_ms = child_started.elapsed().as_millis();
        trace_subprocess_bytes(self.plan, "java-tool", tool_id, "stdout", &output.stdout);
        trace_subprocess_bytes(self.plan, "java-tool", tool_id, "stderr", &output.stderr);

        let duration_ms = started.elapsed().as_millis();
        write_java_tool_console_log(
            &log_path,
            tool_id,
            &main_class,
            duration_ms,
            &classpath_arg,
            args,
            &output,
        )?;

        if output.cancelled {
            eyre::bail!(
                "Java tool {tool_id} was cancelled by Ctrl+C. See {}",
                log_path.display()
            );
        }
        if !output.status.success() {
            tracing::warn!(target: ENGINE_TRACE_TARGET,
                tool_id,
                status = %output.status,
                duration_ms,
                source_validation_ms,
                sdk_validation_ms,
                child_execution_ms,
                log_path = %log_path.display(),
                "java_tool_failed"
            );
            eyre::bail!(
                "Java tool {tool_id} failed with {}. See {}",
                output.status,
                log_path.display()
            );
        }
        tracing::info!(target: ENGINE_TRACE_TARGET,
            tool_id,
            duration_ms,
            source_validation_ms,
            sdk_validation_ms,
            child_execution_ms,
            log_path = %log_path.display(),
            "java_tool_completed"
        );
        tracing::info!(target: ENGINE_TRACE_TARGET, "Java tool {tool_id}: done in {duration_ms} ms");
        Ok(())
    }
}

impl ExecutionContext<'_> {
    fn named_package_input_lock(
        &self,
        path: &Path,
    ) -> eyre::Result<Option<GuardedArtifactReadLock>> {
        #[cfg(target_os = "linux")]
        if self
            .linux_forge
            .lock()
            .map_err(|_poisoned| eyre::eyre!("Linux Forge state poisoned"))?
            .holds(path)?
        {
            // The caller brackets the whole captured classpath with the full
            // held closure check. This exact-role lookup supplies no new byte
            // authority and must not rehash every prior remap for every input.
            return Ok(None);
        }
        Ok(Some(acquire_artifact_path_read_lock_cancellable(
            self.plan.cache_owner.as_deref(),
            path,
            &self.cancellation_token,
        )?))
    }
    pub(in crate::jar_build::engine) fn selected_package_input_paths(
        &self,
    ) -> eyre::Result<ProjectPackageInputPaths> {
        let mut paths =
            project_package_input_paths(&self.plan.cache_dir, self.plan.minecraft_version.as_str());
        // Preserve Windows development's held shared mapping selection as well
        // as the original project-local fallback on other routes.
        paths.reobf_mapping = self.forge_mapping_path("official_to_srg.tsrg")?;
        #[cfg(target_os = "linux")]
        if linux_forge_cache::eligible(self.plan) {
            self.recheck_compiler_image()?;
            let mapping = self
                .linux_forge
                .lock()
                .map_err(|_poisoned| eyre::eyre!("Linux Forge state poisoned"))?
                .path("forge", "official_to_srg.tsrg")?
                .ok_or_else(|| eyre::eyre!("named package lost held mapping"))?;
            paths.reobf_mapping = mapping;
        }
        Ok(paths)
    }
    pub(in crate::jar_build::engine) fn require_named_package_paths(&self) -> eyre::Result<()> {
        let Some((project, target)) = self.plan.catalog_owner() else {
            return Ok(());
        };
        if !self.plan.is_catalog_release() {
            return Ok(());
        }
        self.plan.recheck_named_inputs()?;
        self.plan.recheck_named_sdk()?;
        eyre::ensure!(
            self.plan.minecraft_version.as_str() == target.receipt.minecraft_version
                && project.receipt().target_id == target.receipt.target_id,
            "named Jar lost its target/Minecraft identity"
        );
        let expected = selected_project_jar_output(self.plan)?;
        eyre::ensure!(
            expected == self.plan.rust_output_jar
                && expected != self.plan.gradle_output_jar
                && !self.plan.refresh
                && !self.plan.allow_local_artifact_cache
                && self.plan.artifact_sources.is_empty(),
            "named Jar output/planning authority changed"
        );
        for relative in [
            "project/classes",
            "project/resources",
            "project/staged-resources",
        ] {
            require_named_package_work_tree(&self.plan.cache_dir, relative)?;
        }
        let paths = self.selected_package_input_paths()?;
        require_named_jar_output_path(&self.plan.minecraft_dir, &expected)?;
        for path in [&paths.development_jar, &paths.mixin_reobf_mapping] {
            require_named_jar_output_path(&self.plan.cache_dir, path)?;
        }
        #[cfg(target_os = "linux")]
        if linux_forge_cache::eligible(self.plan) {
            eyre::ensure!(
                paths.reobf_mapping == self.forge_mapping_path("official_to_srg.tsrg")?,
                "named package mapping differs from held output role"
            );
            self.recheck_compiler_image()?;
            return Ok(());
        }
        let shared_forge_preparation = self
            .plan
            .derived_cache_root
            .as_deref()
            .or_else(|| self.plan.common_cache_dir.parent())
            .map(|root| root.join("forge-preparation-v1"));
        let reobf_owner = shared_forge_preparation
            .as_deref()
            .filter(|root| paths.reobf_mapping.starts_with(root))
            .unwrap_or(&self.plan.cache_dir);
        require_named_jar_output_path(reobf_owner, &paths.reobf_mapping)?;
        Ok(())
    }

    pub(in crate::jar_build::engine) fn prepare_named_package_admission(
        &self,
    ) -> eyre::Result<Option<NamedPackageAdmission>> {
        if !self.plan.is_catalog_release() {
            return Ok(None);
        }
        self.require_named_package_paths()?;
        require_named_jar_output_absent(&self.plan.minecraft_dir, &self.plan.rust_output_jar)?;
        if self.plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
            // Only the scoped producer consumer can supply this held path. Merely
            // finding an inherited compile JAR does not confer package authority.
            let classes = self
                .held_neoform_compile_jar
                .ok_or_else(|| eyre::eyre!("named NeoForge package lost its live producer"))?;
            let hash = capture_named_package_hash(classes)?;
            let admission = NamedPackageAdmission {
                files: vec![(
                    "held_neoform_classes".to_owned(),
                    NamedPackageHeldFile::read("held_neoform_classes", classes, &hash)?,
                )],
                held_locks: Vec::new(),
            };
            self.recheck_named_package_admission(Some(&admission))?;
            return Ok(Some(admission));
        }
        refuse_specialsource_jvm_overrides(|name| self.plan.host.value(name))?;
        let resolver = self.plan.resolver(&self.cancellation_token)?;
        let classpath = self.package_reobfuscation_classpath(&resolver)?;
        eyre::ensure!(
            classpath.len() <= NAMED_JAR_MAX_CLASSPATH,
            "named Jar classpath exceeds bound"
        );
        let pins = self.named_package_classpath_pins(&resolver)?;
        let paths = self.selected_package_input_paths()?;
        let official = paths.reobf_mapping;
        let mixin = paths.mixin_reobf_mapping;
        let tool = self.artifact(ArtifactId::from("tool-specialsource"))?;
        eyre::ensure!(
            tool.coordinate.as_deref() == Some(NAMED_JAR_TOOL_COORDINATE)
                && tool.provenance.hash.to_string() == NAMED_JAR_TOOL_HASH,
            "named Jar admission tool differs from original pin"
        );
        let tool_hash = ContentHash::parse(NAMED_JAR_TOOL_HASH).map_err(|e| eyre::eyre!(e))?;
        let mut requests = vec![
            ("tool", &tool.cache_path, tool_hash),
            (
                "official_to_srg",
                &official,
                capture_named_package_hash(&official)?,
            ),
            (
                "package_mixin_reobfuscation",
                &mixin,
                capture_named_mixin_hash(&mixin)?,
            ),
        ];
        for path in &classpath {
            requests.push((
                "live_classpath",
                path,
                *pins
                    .get(path)
                    .ok_or_else(|| eyre::eyre!("unbound named Jar admission classpath input"))?,
            ));
        }
        let mut admission = NamedPackageAdmission {
            files: Vec::new(),
            held_locks: Vec::new(),
        };
        let mut held_bytes = 0_u64;
        for (role, path, expected) in requests {
            self.assert_allowed_input(path)?;
            if let Some(lock) = self.named_package_input_lock(path)? {
                admission.held_locks.push(lock);
            }
            let held = NamedPackageHeldFile::read(role, path, &expected)?;
            held_bytes = held_bytes
                .checked_add(held.bytes())
                .ok_or_else(|| eyre::eyre!("held admission budget overflow"))?;
            eyre::ensure!(
                held_bytes <= NAMED_JAR_MAX_HELD_BYTES,
                "named Jar admission exceeds held byte bound"
            );
            admission.files.push((role.to_owned(), held));
        }
        eyre::ensure!(
            read_main_class(&tool.cache_path)? == NAMED_JAR_MAIN,
            "named Jar admission tool Main-Class differs from locked recipe"
        );
        self.recheck_named_package_admission(Some(&admission))?;
        Ok(Some(admission))
    }

    pub(in crate::jar_build::engine) fn recheck_named_package_admission(
        &self,
        admission: Option<&NamedPackageAdmission>,
    ) -> eyre::Result<()> {
        let Some(admission) = admission else {
            eyre::ensure!(
                !self.plan.is_catalog_release(),
                "named Jar lost its held admission"
            );
            return Ok(());
        };
        self.bail_if_cancelled()?;
        eyre::ensure!(
            self.plan.is_catalog_release(),
            "named Jar admission requires its checked catalog release owner"
        );
        self.require_named_package_paths()?;
        admission.recheck()?;
        require_named_jar_output_absent(&self.plan.minecraft_dir, &self.plan.rust_output_jar)
    }

    // All collected generated JARs must have recipe-derived names, not presence authority.
    fn named_package_generated_pins(
        &self,
        resolver: &Resolver,
    ) -> eyre::Result<BTreeMap<PathBuf, ContentHash>> {
        let mut pins = BTreeMap::new();
        let root = self.plan.cache_dir.join("dependencies");
        #[cfg(target_os = "linux")]
        let shared = linux_forge_cache::eligible(self.plan);
        #[cfg(not(target_os = "linux"))]
        let shared = false;
        if !shared {
            require_named_jar_cache_tree(&root)?;
        }
        self.recheck_compiler_image()?;
        let mapping = self.forge_mapping_path("srg_to_official.tsrg")?;
        let mapping_hash = capture_named_package_hash(&mapping)?;
        let lockfile = self
            .plan
            .lockfile
            .as_ref()
            .ok_or_else(|| eyre::eyre!("missing lockfile for catalog release packaging"))?;
        let mut allowed = BTreeSet::new();
        for dependency in self
            .plan
            .dependencies
            .iter()
            .filter(|d| requires_forge_dependency_deobf(d))
        {
            let coordinate = MavenCoordinate::parse(&dependency.resolved_notation)?;
            let notation = coordinate.to_string();
            let pin = lockfile
                .artifacts
                .iter()
                .find(|artifact| artifact.coordinate.as_deref() == Some(notation.as_str()))
                .ok_or_else(|| eyre::eyre!("missing lockfile pin for {notation}"))?;
            let input_hash = pin.hash;
            allowed.insert(remapped_dependency_output_path(
                &root,
                &input_hash,
                &mapping_hash,
                &coordinate,
            ));
            allowed.insert(specialsource_dependency_output_path(
                &root,
                &input_hash,
                &mapping_hash,
                &coordinate,
            ));
        }
        // The build coordinator keeps validated shared remap files held until
        // packaging finishes. Ignore stale project copies when that exact
        // producer selection is available.
        let selected = self
            .selected_dependency_remaps
            .lock()
            .map_err(|_poisoned| eyre::eyre!("Selected remap paths poisoned"))?;
        let collected = if let Some(paths) = selected.as_ref() {
            allowed.extend(paths.iter().cloned());
            paths.clone()
        } else {
            collect_jars(self, &root)?
        };
        for path in collected {
            require_named_generated_jar(&allowed, &path)?;
            insert_named_jar_pin(&mut pins, path.clone(), capture_named_package_hash(&path)?)?;
        }
        let loader = loader_dev_compile_jar(self)?;
        insert_named_jar_pin(
            &mut pins,
            loader.clone(),
            capture_named_package_hash(&loader)?,
        )?;
        // No resolver request/acquisition is made here.
        let _ = resolver;
        Ok(pins)
    }

    pub(in crate::jar_build::engine) fn package_reobfuscation_classpath(
        &self,
        resolver: &Resolver,
    ) -> eyre::Result<Vec<PathBuf>> {
        if self.plan.is_catalog_release() {
            self.named_package_generated_pins(resolver)?;
        }
        let antlr = resolve_antlr_classpath(self, resolver)?;
        resolve_project_compile_classpath(self, resolver, &antlr)
    }

    fn named_package_classpath_pins(
        &self,
        resolver: &Resolver,
    ) -> eyre::Result<BTreeMap<PathBuf, ContentHash>> {
        let lockfile = self
            .plan
            .lockfile
            .as_ref()
            .ok_or_else(|| eyre::eyre!("missing lockfile for catalog release packaging"))?;
        let mut pins = self.named_package_generated_pins(resolver)?;
        for artifact in &lockfile.artifacts {
            if let Some(coordinate) = &artifact.coordinate {
                let coordinate = MavenCoordinate::parse(coordinate)?;
                insert_named_jar_pin(
                    &mut pins,
                    resolver.cache_path_for(&coordinate),
                    artifact.hash,
                )?;
            }
        }
        let authenticated = self
            .plan
            .minecraft
            .authenticated_inputs
            .as_ref()
            .ok_or_else(|| {
                eyre::eyre!("named Jar requires authenticated Minecraft library descendants")
            })?;
        for request in authenticated.libraries() {
            let path = self.plan.minecraft_libraries_dir.join(
                request
                    .library_relative_path()
                    .ok_or_else(|| eyre::eyre!("authenticated library lost exact path"))?,
            );
            insert_named_jar_pin(&mut pins, path, *request.expected_hash())?;
        }
        Ok(pins)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "Separate exact Jar effect boundary and durable failure receipt."
    )]
    pub(in crate::jar_build::engine) fn run_project_package_specialsource(
        &self,
        classpath: &[PathBuf],
        args: &[String],
        diagnostic: &Path,
        fresh: Option<&fresh_jar_output::FreshJarOutput>,
    ) -> eyre::Result<()> {
        let writer_output = project_package_writer_output(self.plan, fresh)?;
        let paths = self.selected_package_input_paths()?;
        if fresh.is_some() {
            require_named_jar_invocation(
                args,
                &paths.development_jar,
                writer_output,
                &paths.reobf_mapping,
                &paths.mixin_reobf_mapping,
            )?;
        }
        if !self.plan.is_catalog_release() {
            return self.run_java_tool_with_classpath(
                "tool-specialsource",
                &[],
                classpath,
                args,
                diagnostic,
            );
        }
        self.require_named_package_paths()?;
        self.bail_if_cancelled()?;
        let project_root = self.plan.cache_dir.join("project");
        let ProjectPackageInputPaths {
            development_jar: input,
            reobf_mapping: official,
            mixin_reobf_mapping: mixin,
        } = paths;
        eyre::ensure!(
            diagnostic == project_root.join("reobf"),
            "named Jar refuses changed diagnostic path"
        );
        require_named_jar_invocation(args, &input, writer_output, &official, &mixin)?;
        require_named_package_writer_absent(self.plan, writer_output, fresh)?;
        let resolver = self.plan.resolver(&self.cancellation_token)?;
        eyre::ensure!(
            classpath == self.package_reobfuscation_classpath(&resolver)?
                && classpath.len() <= NAMED_JAR_MAX_CLASSPATH,
            "named Jar live classpath changed/exceeds bound"
        );
        let pins = self.named_package_classpath_pins(&resolver)?;
        let tool = self.artifact(ArtifactId::from("tool-specialsource"))?;
        eyre::ensure!(
            tool.coordinate.as_deref() == Some(NAMED_JAR_TOOL_COORDINATE)
                && tool.provenance.hash.to_string() == NAMED_JAR_TOOL_HASH,
            "named Jar resolved tool differs from original pin"
        );
        let hash = ContentHash::parse(NAMED_JAR_TOOL_HASH).map_err(|e| eyre::eyre!(e))?;
        let mut files = Vec::new();
        let mut read_locks = Vec::new();
        let mut held_bytes = 0_u64;
        let mut requests = vec![
            ("tool", &tool.cache_path, hash),
            (
                "development_jar",
                &input,
                capture_named_package_hash(&input)?,
            ),
            (
                "official_to_srg",
                &official,
                capture_named_package_hash(&official)?,
            ),
            (
                "package_mixin_reobfuscation",
                &mixin,
                capture_named_mixin_hash(&mixin)?,
            ),
        ];
        for path in classpath {
            let expected = pins
                .get(path)
                .copied()
                .ok_or_else(|| eyre::eyre!("unbound named Jar classpath input"))?;
            requests.push(("live_classpath", path, expected));
        }
        for (role, path, expected) in requests {
            require_named_jar_path(path)?;
            self.assert_allowed_input(path)?;
            if let Some(lock) = self.named_package_input_lock(path)? {
                read_locks.push(lock);
            }
            let held = NamedPackageHeldFile::read(role, path, &expected)?;
            held_bytes = held_bytes
                .checked_add(held.bytes())
                .ok_or_else(|| eyre::eyre!("held input budget overflow"))?;
            eyre::ensure!(
                held_bytes <= NAMED_JAR_MAX_HELD_BYTES,
                "named Jar held inputs exceed aggregate bound"
            );
            files.push((role.to_owned(), held));
        }
        let main = read_main_class(&tool.cache_path)?;
        eyre::ensure!(
            main == NAMED_JAR_MAIN,
            "named Jar tool Main-Class differs from locked recipe"
        );
        require_named_jar_path(&self.plan.java.executable)?;
        #[cfg(windows)]
        eyre::ensure!(
            specialsource_path_utf16_units(&self.plan.java.executable)? < 260,
            "named Jar requires verified normal short SDK executable spelling"
        );
        refuse_specialsource_jvm_overrides(|name| self.plan.host.value(name))?;
        create_specialsource_diagnostic_directory(&project_root, diagnostic)?;
        let scratch = RetainedSpecialSourceScratch::create(self.plan.host.temporary_directory()?)?;
        let full_classpath = dedup_paths_preserve_order(
            once(tool.cache_path.clone())
                .chain(classpath.iter().cloned())
                .collect(),
        );
        let classpath_arg = join_classpath(&full_classpath);
        let mut java_args = Vec::new();
        java_mitigation::prepend_java4shell_mitigation_args(&mut java_args, Some(&self.plan.host));
        java_args.extend(["-cp".to_owned(), classpath_arg.clone(), main.clone()]);
        java_args.extend_from_slice(args);
        let contents = encoded_java_argfile(java_args);
        eyre::ensure!(
            contents.len() <= NAMED_JAR_MAX_ARGFILE_BYTES,
            "named Jar argument file exceeds bound"
        );
        let mut original_args =
            NamedPackageDiagnosticFile::create(&project_root, diagnostic, "argfile")?;
        original_args.held.write_all(contents.as_bytes())?;
        original_args.held.sync_all()?;
        let console_log =
            NamedPackageDiagnosticFile::create(&project_root, diagnostic, "console_log")?;
        let transport = java_tool_argfile_transport(contents.as_bytes())?;
        let java_trust = self
            .plan
            .java_trust
            .for_major(self.plan.java.major_version)?;
        let mut receipt = NamedPackageLaunchReceipt::prepared(
            self,
            &files,
            diagnostic,
            &scratch.path,
            &original_args.path,
            transport.path(),
            &console_log.path,
            contents.as_bytes(),
            writer_output,
        )?;
        receipt.java_trust_sha256 = java_trust.as_deref().map(JavaTrust::identity);
        receipt.persist()?;
        let preflight = (|| {
            self.bail_if_cancelled()?;
            self.plan.recheck_named_inputs()?;
            self.plan.recheck_named_sdk()?;
            self.require_named_package_paths()?;
            refuse_specialsource_jvm_overrides(|name| self.plan.host.value(name))?;
            for (_, file) in &files {
                file.recheck()?;
            }
            scratch.recheck_empty()?;
            original_args.recheck()?;
            console_log.recheck()?;
            eyre::ensure!(
                read_named_authenticated_file(
                    &original_args.path,
                    u64::try_from(NAMED_JAR_MAX_ARGFILE_BYTES)?
                )? == contents.as_bytes()
                    && console_log.held.metadata()?.len() == 0,
                "named Jar diagnostics changed before launch"
            );
            require_named_package_writer_absent(self.plan, writer_output, fresh)?;
            if let Some(output) = fresh {
                output.recheck_absent()?;
            }
            eyre::ensure!(
                read_named_authenticated_file(
                    transport.path(),
                    u64::try_from(NAMED_JAR_MAX_ARGFILE_BYTES)?
                )? == contents.as_bytes(),
                "named Jar argument transport changed"
            );
            Ok::<(), eyre::Report>(())
        })();
        if let Err(error) = preflight {
            "preflight_refused".clone_into(&mut receipt.phase);
            let _ = receipt.persist_secondary();
            return Err(error);
        }
        let mut command = Command::new(&self.plan.java.executable);
        self.plan.host.configure_java_process(&mut command);
        if let Some(trust) = &java_trust {
            trust.apply_java(&mut command)?;
        }
        command
            .arg(java_tool_argfile_argument(transport.path())?)
            .current_dir(&scratch.path);
        let started = Instant::now();
        let mut observer_error = None;
        let output = run_command_capture_output_observing_spawn(
            &self.cancellation_token,
            &mut command,
            "tool-specialsource-package",
            |spawn| {
                receipt.observe(spawn);
                observer_error = receipt.persist_secondary();
            },
        );
        JavaTrust::recheck_optional(java_trust.as_deref())?;
        let output = match output {
            Ok(output) => output,
            Err(error) => {
                if receipt.child_created {
                    "capture_failed".clone_into(&mut receipt.phase);
                } else if receipt.phase == "prepared" {
                    "preflight_refused".clone_into(&mut receipt.phase);
                }
                if let Some(io) = error.downcast_ref::<io::Error>() {
                    receipt.io_error_kind = Some(format!("{:?}", io.kind()));
                    receipt.raw_os_error = io.raw_os_error();
                }
                let _ = receipt.persist_secondary();
                return Err(error)
                    .wrap_err("Failed reviewed named Jar SpecialSource package launch");
            }
        };
        receipt.child_status = Some(output.status.to_string());
        receipt.cancelled = output.cancelled;
        if output.cancelled {
            "cancelled"
        } else {
            "child_exited"
        }
        .clone_into(&mut receipt.phase);
        let child_receipt_error = receipt.persist_secondary();
        console_log.recheck()?;
        eyre::ensure!(
            console_log.held.metadata()?.len() == 0,
            "named Jar created console leaf changed"
        );
        let log = &console_log.path;
        write_java_tool_console_log(
            log,
            "tool-specialsource-package",
            &main,
            started.elapsed().as_millis(),
            &classpath_arg,
            args,
            &output,
        )?;
        if output.cancelled || !output.status.success() {
            let _ = receipt.persist_secondary();
            eyre::bail!(
                "Named Jar SpecialSource failed/cancelled; retained scratch {} and log {}",
                scratch.path.display(),
                log.display()
            );
        }
        self.require_named_package_paths()?;
        let hash = capture_named_package_hash(writer_output)?;
        let produced = ReviewedSpecialSourceFile::read(writer_output, &hash)?;
        produced.recheck()?;
        receipt.output_content_hash = Some(produced.content_hash.to_string());
        receipt.output_bytes = Some(produced.bytes);
        "writer_completed".clone_into(&mut receipt.phase);
        let final_error = receipt.persist_secondary();
        if let Some(error) = observer_error.or(child_receipt_error).or(final_error) {
            return Err(error)
                .wrap_err("Named Jar writer completed but durable receipt was not persisted");
        }
        // Locks and all held inputs outlive the child and its output hash/receipt.
        drop(read_locks);
        Ok(())
    }
}

#[cfg(target_os = "linux")]
impl ExecutionContext<'_> {
    pub(in crate::jar_build::engine) fn run_dependency_specialsource(
        &self,
        input: &ArtifactPlan,
        destination: SpecialSourceOutput<'_>,
        mapping: &Path,
        mapping_hash: ContentHash,
        coordinate: &MavenCoordinate,
        diagnostic_dir: &Path,
    ) -> eyre::Result<()> {
        self.run_dependency_specialsource_selected(
            input,
            destination,
            mapping,
            mapping_hash,
            coordinate,
            diagnostic_dir,
            None,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Keep the original exact recipe/launch receipt and the typed owned destination in one admission lifecycle."
    )]
    pub(in crate::jar_build::engine) fn run_dependency_specialsource_selected(
        &self,
        input: &ArtifactPlan,
        destination: SpecialSourceOutput<'_>,
        mapping: &Path,
        mapping_hash: ContentHash,
        coordinate: &MavenCoordinate,
        diagnostic_dir: &Path,
        owned: Option<&OwnedDependencyRemapOutput<'_>>,
    ) -> eyre::Result<()> {
        let (output, _recipe_output) = match destination {
            SpecialSourceOutput::Direct(path) => (path, path),
            SpecialSourceOutput::Pending(pending) => (pending.path(), pending.path()),
        };
        let _ = (mapping_hash, coordinate);
        if let Some(owned) = owned {
            owned.require(self, output, diagnostic_dir, mapping)?;
            match fs::symlink_metadata(output) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                _ => {
                    eyre::bail!("owned remap output already exists or cannot be checked");
                }
            }
        }
        if self.plan.identity.is_catalog_owned() {
            // The captured profile retains its exact tool and arguments.
            // Only the process cwd is transported: CreateProcess rejects
            // deep projection paths even with a verbatim prefix. All three
            // SpecialSource file arguments are validated absolute paths.
            let args = specialsource_dependency_arguments(&input.cache_path, output, mapping)?;
            create_specialsource_diagnostic_directory(&self.plan.cache_dir, diagnostic_dir)?;
            let scratch =
                RetainedSpecialSourceScratch::create(self.plan.host.temporary_directory()?)?;
            return self.run_java_tool_with_classpath_and_scratch(
                "tool-specialsource",
                &[],
                &[],
                &args,
                diagnostic_dir,
                Some(&scratch),
            );
        }
        // Reconstruct the original caller, including its path spelling.
        // Specialized validation must not change any legacy/other recipe.
        self.run_java_tool_with_classpath(
            "tool-specialsource",
            &[],
            &[],
            &[
                "--in-jar".to_owned(),
                input.cache_path.display().to_string(),
                "--out-jar".to_owned(),
                output.display().to_string(),
                "--srg-in".to_owned(),
                mapping.display().to_string(),
                "--live".to_owned(),
            ],
            diagnostic_dir,
        )
    }
}

fn is_regular_non_reparse_file(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        metadata.is_file() && metadata.file_attributes() & 0x400 == 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_file() && !metadata.is_symlink()
    }
}
