use super::*;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::jar_build::apply_java4shell_mitigation_to_command;
use std::ffi::OsStr;
use std::fs;
use std::iter;
use std::process::Command;
use std::time::Duration;
use zip::write::SimpleFileOptions;

#[derive(Debug, Facet)]
pub struct InspectionQualifyArgs {
    /// JDK containing javac, java and javap.
    #[facet(args::named)]
    pub java_home: PathBuf,
    /// Fresh output directory for both JARs and Explorer workspaces.
    #[facet(args::named)]
    pub output: PathBuf,
    /// Manifested development project for the headless Explorer probes.
    #[facet(default, args::named)]
    pub projection: Option<PathBuf>,
    /// Existing Gson, Guava and Commons Codec classpath (repeat for each path).
    #[facet(default, args::named)]
    pub classpath: Vec<PathBuf>,
}

fn fixture_declarations(old: bool) -> [(&'static str, &'static str); 10] {
    let membership = if old { "Removed" } else { "Added" };
    [
        (
            "A",
            if old {
                "class A { int n(){return 1;} }"
            } else {
                "class A { int n(){return 2;} }"
            },
        ),
        ("Same", "class Same {}"),
        (
            "Debug",
            if old {
                "class Debug { int n(){ return 1; } }"
            } else {
                "\n\nclass Debug { int n(){ return 1; } }"
            },
        ),
        (
            "Signature",
            if old {
                "public class Signature { int n(){return 1;} }"
            } else {
                "class Signature { int n(){return 1;} }"
            },
        ),
        (
            "Order",
            if old {
                "class Order { int a(){return 1;} int b(){return 2;} }"
            } else {
                "class Order { int b(){return 2;} int a(){return 1;} }"
            },
        ),
        (
            "Swap",
            if old {
                "class Swap { int a(){return 1;} int b(){return 2;} }"
            } else {
                "class Swap { int b(){return 1;} int a(){return 2;} }"
            },
        ),
        (
            "Descriptor",
            if old {
                "class Descriptor { Object f(){return null;} }"
            } else {
                "class Descriptor { String f(){return null;} }"
            },
        ),
        (
            "Lookup",
            if old {
                "class Lookup { int f(int n){switch(n){case -1:return 1;case 100:return 2;default:return 3;}}}"
            } else {
                "class Lookup { int f(int n){switch(n){case -1:return 1;case 100:return 2;default:return 4;}}}"
            },
        ),
        (
            "Table",
            if old {
                "class Table { int f(int n){switch(n){case 1:return 1;case 2:return 2;case 3:return 3;default:return 4;}}}"
            } else {
                "class Table { int f(int n){switch(n){case 1:return 1;case 2:return 2;case 3:return 3;default:return 5;}}}"
            },
        ),
        (
            membership,
            if old {
                "class Removed {}"
            } else {
                "class Added {}"
            },
        ),
    ]
}

fn fixture(
    root: &Path,
    name: &str,
    java_home: &Path,
    cancel: &CancellationToken,
) -> Result<(PathBuf, PathBuf)> {
    let dir = root.join(name);
    fs::create_dir(&dir)?;
    let old = name == "old";
    let declarations = fixture_declarations(old);
    let mut cmd = Command::new(jdk_tool(java_home, "javac"));
    cmd.arg("-g");
    for (class, data) in &declarations {
        let filename = dir.join(format!("{class}.java"));
        fs::write(&filename, format!("{data}\n"))?;
        cmd.arg(filename);
    }
    run_jdk(&mut cmd, cancel, Duration::from_secs(90))?;
    let mixed: &[u8] = if old { b"old text\n" } else { b"\0\xff" };
    fs::write(dir.join("mixed.txt"), mixed)?;
    let jar_path = root.join(format!("{name}.jar"));
    let mut jar = zip::ZipWriter::new(File::create_new(&jar_path)?);
    for (class, _) in declarations {
        let file = format!("{class}.class");
        jar.start_file(&file, SimpleFileOptions::default())?;
        jar.write_all(&fs::read(dir.join(&file))?)?;
    }
    for (path, bytes) in [
        ("resource.txt", name.as_bytes()),
        (
            if old { "removed.txt" } else { "added.txt" },
            name.as_bytes(),
        ),
        (
            "binary.dat",
            if old { &b"\0\xff"[..] } else { &b"\0\xfe"[..] },
        ),
        ("mixed.dat", mixed),
    ] {
        jar.start_file(path, SimpleFileOptions::default())?;
        jar.write_all(bytes)?;
    }
    jar.finish()?;
    Ok((dir, jar_path))
}

impl InspectionQualifyArgs {
    pub(in super::super) fn invoke(
        mut self,
        cancel: &CancellationToken,
        invocation_dir: &Path,
        host: &MinecraftToolchainEnvironment,
    ) -> Result<CliOutput> {
        let base = sfm_core::paths::InvocationDirectory::new(invocation_dir)?;
        self.java_home = base.resolve(&self.java_home)?;
        self.projection = self
            .projection
            .as_deref()
            .map(|p| base.resolve(p))
            .transpose()?;
        ensure!(
            self.projection.is_some() != self.classpath.is_empty(),
            "Supply --projection and --classpath together"
        );
        let out = base.resolve(&self.output)?;
        fs::create_dir(&out)?;
        let (old, new) = rayon::join(
            || fixture(&out, "old", &self.java_home, cancel),
            || fixture(&out, "new", &self.java_home, cancel),
        );
        let ((old_source, old), (new_source, new)) = (old?, new?);
        let mut request = Request {
            schema: "sfm:explorer-inspection-request@1".into(),
            comparisons: vec![
                Input::Jar {
                    label: "Fixture JAR".into(),
                    old: old.to_string_lossy().into(),
                    new: new.to_string_lossy().into(),
                    class_evidence: None,
                },
                release::strict_source(
                    "Fixture working trees".into(),
                    ComparisonInput::Directory {
                        root: old_source.to_string_lossy().into(),
                    },
                    ComparisonInput::Directory {
                        root: new_source.to_string_lossy().into(),
                    },
                ),
            ],
        };
        let workspace = prepare(&request, Some(&jdk_tool(&self.java_home, "javap")), cancel)?;
        for r in &workspace.roots {
            ensure!(r.error.is_none(), "{}: {:?}", r.label, r.error);
        }
        validate_fixture(&workspace)?;
        let fixture_file = out.join("fixture.sfm-inspection.json");
        write_workspace(&fixture_file, &workspace)?;
        ensure!(
            write_workspace(&fixture_file, &workspace).is_err(),
            "Workspace was overwritten"
        );
        if let Input::Jar { old, .. } = &mut request.comparisons[0] {
            *old = out.join("missing.jar").to_string_lossy().into();
        }
        let missing_file = out.join("missing.sfm-inspection.json");
        let missing = prepare(&request, None, cancel)?;
        ensure!(
            missing.roots[0].error.is_some()
                && missing.roots[0].pairs.is_empty()
                && missing.roots[1].error.is_none(),
            "Root isolation failed"
        );
        write_workspace(&missing_file, &missing)?;
        if let Some(projection) = self.projection {
            let classpath = env::join_paths(
                self.classpath
                    .iter()
                    .map(|p| base.resolve(p))
                    .collect::<Result<Vec<_>>>()?,
            )?;
            probes(
                &self.java_home,
                host,
                &projection,
                &out,
                &classpath,
                &fixture_file,
                &missing_file,
                cancel,
            )?;
        }
        Ok(CliOutput::facet((
            "inspection qualification passed",
            out.to_string_lossy().into_owned(),
        )))
    }
}
fn validate_fixture(workspace: &Workspace) -> Result<()> {
    let find = |i: usize, path: &str| {
        workspace.roots[i]
            .pairs
            .iter()
            .find(|p| p.path == path)
            .ok_or_else(|| eyre::eyre!("Missing fixture pair {path}"))
    };
    for (name, expected) in [
        ("A", "instruction-view-changed"),
        ("Debug", "printed-debug-only"),
        ("Same", "exact"),
        ("Signature", "class-view-changed"),
        ("Order", "class-view-changed"),
        ("Swap", "instruction-view-changed"),
        ("Descriptor", "class-view-changed"),
        ("Lookup", "instruction-view-changed"),
        ("Table", "instruction-view-changed"),
        ("Removed", "removed"),
        ("Added", "added"),
    ] {
        let pair = find(0, &format!("{name}.class"))?;
        ensure!(
            pair.classification == expected,
            "{name}: expected {expected}, got {}",
            pair.classification
        );
    }
    ensure!(
        find(1, "Debug.java")?.classification == "source-whitespace",
        "Source whitespace fixture failed"
    );
    ensure!(
        find(1, "A.java")?
            .representations
            .iter()
            .any(|r| r.label == "Java structured diff" && r.surface_json.is_some()),
        "Missing Java source map"
    );
    for (side, name) in [(0, "binary.dat"), (0, "mixed.dat"), (1, "mixed.txt")] {
        ensure!(
            find(side, name)?
                .representations
                .iter()
                .all(|r| r.filename != "view.diff"),
            "Text diff for binary member {name}"
        );
    }
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "Pass captured JVM controls with the selected JDK and the existing probe inputs."
)]
fn probes(
    jdk: &Path,
    host: &MinecraftToolchainEnvironment,
    projection: &Path,
    out: &Path,
    dependencies: &OsStr,
    fixture: &Path,
    missing: &Path,
    cancel: &CancellationToken,
) -> Result<()> {
    let classes = out.join("java-classes");
    fs::create_dir(&classes)?;
    let javac = jdk_tool(jdk, "javac");
    let mut compile = Command::new(javac);
    compile
        .args(["-proc:none", "-cp"])
        .arg(dependencies)
        .arg("-sourcepath")
        .arg(projection.join("src/main/java"))
        .arg("-d")
        .arg(&classes);
    macro_rules! probe {
        ($name:literal) => {{
            let name = concat!($name, ".java");
            let path = out.join(name);
            fs::write(
                &path,
                include_bytes!(concat!(
                    "../../../../tests/fixtures/release-inspection/",
                    $name,
                    ".java"
                )),
            )?;
            compile.arg(path);
        }};
    }
    probe!("InspectionProbe");
    probe!("QualificationProbe");
    probe!("InspectionSearchProbe");
    probe!("DecorationProbe");
    probe!("NucleoAdapterProbe");
    probe!("NucleoIntegrationProbe");
    probe!("NucleoProjectionProbe");
    probe!("CoreChecks");
    run_jdk(&mut compile, cancel, Duration::from_secs(120))?;
    let cp = env::join_paths(iter::once(classes).chain(env::split_paths(dependencies)))?;
    for (class, args) in [
        ("InspectionProbe", vec![fixture, missing]),
        ("QualificationProbe", vec![fixture]),
        ("InspectionSearchProbe", vec![fixture]),
        (
            "ca.teamdman.sfm.client.review.release_review.DecorationProbe",
            vec![],
        ),
        ("NucleoAdapterProbe", vec![]),
        ("CoreChecks", vec![]),
        ("NucleoIntegrationProbe", vec![]),
        ("NucleoProjectionProbe", vec![]),
    ] {
        let mut cmd = Command::new(jdk_tool(jdk, "java"));
        apply_java4shell_mitigation_to_command(&mut cmd, &[], Some(host));
        cmd.args(["-Xmx256m", "-cp"]).arg(&cp).arg(class).args(args);
        fs::write(
            out.join(format!("{class}.log")),
            run_jdk(&mut cmd, cancel, Duration::from_secs(120))?,
        )?;
    }
    Ok(())
}
