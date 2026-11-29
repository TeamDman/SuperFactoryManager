use super::snapshot::cli_inputs;
use super::tooling_file::ToolingFile;
use super::tooling_receipt::ToolingReceipt;
use crate::cancellation::CancellationToken;
use crate::source_projection::checked_path::validate_relative_path;
use crate::source_projection::core_catalog::read_bounded_input;
use crate::source_projection::provenance::sha256;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use gix::objs::Kind;
use gix::objs::Write as _;
use gix::refs::transaction::PreviousValue;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;

const REGISTRY: &str = "index.crates.io-1949cf8c6b5b557f";
const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";
const MAX_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Facet)]
pub(super) struct CargoGraph {
    packages: Vec<Package>,
    resolve: Resolution,
}
#[derive(Facet)]
struct Package {
    id: String,
    name: String,
    version: String,
    source: Option<String>,
    manifest_path: String,
    targets: Vec<Target>,
}
#[derive(Facet)]
struct Resolution {
    root: Option<String>,
    nodes: Vec<Node>,
}
#[derive(Facet)]
struct Node {
    id: String,
    dependencies: Vec<String>,
}
#[derive(Facet)]
struct Target {
    src_path: String,
    kind: Vec<String>,
}

struct Context<'a> {
    dir: &'a Path,
    files: BTreeMap<String, ToolingFile>,
    bytes: u64,
}

impl Context<'_> {
    fn record(&mut self, path: &str, data: &[u8], parent: &str) -> Result<()> {
        validate_relative_path(path)?;
        self.bytes += data.len() as u64;
        ensure!(self.bytes <= MAX_BYTES, "Tooling context exceeds 512 MiB");
        ensure!(
            self.files
                .insert(
                    path.to_owned(),
                    ToolingFile {
                        sha256: sha256(data),
                        bytes: data.len() as u64,
                        parent: parent.to_owned()
                    }
                )
                .is_none(),
            "Duplicate tooling context output {path}"
        );
        Ok(())
    }

    fn write(&mut self, path: &str, data: &[u8], parent: &str) -> Result<()> {
        self.record(path, data, parent)?;
        let path = self.dir.join(path);
        fs::create_dir_all(
            path.parent()
                .ok_or_else(|| eyre::eyre!("context path has parent"))?,
        )?;
        fs::File::create_new(path)?.write_all(data)?;
        Ok(())
    }
}

fn registry_name(name: &str) -> Result<String> {
    ensure!(
        !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')),
        "Invalid crates.io package name"
    );
    let name = name.to_ascii_lowercase();
    Ok(match name.len() {
        1 => format!("1/{name}"),
        2 => format!("2/{name}"),
        3 => format!("3/{}/{name}", &name[..1]),
        _ => format!("{}/{}/{name}", &name[..2], &name[2..4]),
    })
}

fn cargo_path(path: &Path) -> Result<String> {
    Ok(path
        .to_str()
        .ok_or_else(|| eyre::eyre!("Non-UTF-8 Cargo path"))?
        .replace('\\', "/"))
}

impl CargoGraph {
    fn reachable(&self) -> Result<Vec<&Package>> {
        let root = self
            .resolve
            .root
            .as_deref()
            .ok_or_else(|| eyre::eyre!("Missing Cargo resolve root"))?;
        let nodes: BTreeMap<_, _> = self
            .resolve
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), n))
            .collect();
        let mut todo = vec![root];
        let mut seen = BTreeSet::new();
        while let Some(id) = todo.pop() {
            if seen.insert(id) {
                let node = nodes
                    .get(id)
                    .ok_or_else(|| eyre::eyre!("Missing Cargo node {id}"))?;
                todo.extend(node.dependencies.iter().map(String::as_str));
            }
        }
        let result: Vec<_> = self
            .packages
            .iter()
            .filter(|p| seen.contains(p.id.as_str()))
            .collect();
        ensure!(result.len() == seen.len(), "Missing resolved Cargo package");
        Ok(result)
    }
}

fn export_tree(
    repo: &gix::Repository,
    target: &gix::Repository,
    tree: gix::ObjectId,
    token: &CancellationToken,
) -> Result<()> {
    let mut pending = vec![tree];
    let mut seen = BTreeSet::new();
    while let Some(id) = pending.pop() {
        token.bail_if_cancelled()?;
        if !seen.insert(id) {
            continue;
        }
        let obj = repo.find_object(id)?;
        ensure!(
            matches!(obj.kind, Kind::Tree | Kind::Blob),
            "Unsupported Cargo Git object"
        );
        if obj.kind == Kind::Tree {
            let tree = gix::objs::TreeRef::from_bytes(&obj.data, repo.object_hash())?;
            for entry in tree.entries {
                ensure!(
                    !entry.mode.is_commit(),
                    "Cargo Git bootstrap cannot export an unresolved submodule"
                );
                pending.push(entry.oid.to_owned());
            }
        }
        ensure!(
            target
                .write_buf(obj.kind, &obj.data)
                .map_err(|error| eyre::eyre!("{error}"))?
                == id,
            "Cargo Git tree/object changed"
        );
    }
    Ok(())
}

// Cargo gives each repository a directory under git/checkouts and uses the same name in
// git/db. Export the pinned commit and its tree without copying the checkout's config or hooks.
fn export_commits(
    ctx: &mut Context<'_>,
    cargo_home: &Path,
    commits: &BTreeMap<(String, String), PathBuf>,
    token: &CancellationToken,
) -> Result<()> {
    let mut shallow = BTreeMap::<String, BTreeSet<String>>::new();
    for ((source, rev), manifest) in commits {
        token.bail_if_cancelled()?;
        let repo = gix::discover(
            manifest
                .parent()
                .ok_or_else(|| eyre::eyre!("missing Git package directory"))?,
        )?;
        let checkout = repo
            .workdir()
            .ok_or_else(|| eyre::eyre!("Cargo Git package has no checkout"))?;
        let paths = dunce::canonicalize(checkout)?;
        let git_checkouts = dunce::canonicalize(cargo_home.join("git/checkouts"))?;
        let slot = paths
            .strip_prefix(&git_checkouts)?
            .components()
            .next()
            .ok_or_else(|| eyre::eyre!("Missing Cargo checkout slot"))?;
        let slot = slot
            .as_os_str()
            .to_str()
            .ok_or_else(|| eyre::eyre!("Invalid Cargo checkout name"))?;
        validate_relative_path(slot)?;
        let relative = format!("cargo/git/db/{slot}");
        let path = ctx.dir.join(&relative);
        let target = if shallow.contains_key(&relative) {
            gix::open(&path)?
        } else {
            fs::create_dir_all(
                path.parent()
                    .ok_or_else(|| eyre::eyre!("Cargo DB has parent"))?,
            )?;
            gix::init_bare(&path)?
        };
        let oid = gix::ObjectId::from_hex(rev.as_bytes())?;
        let commit = repo.find_commit(oid)?;
        let tree = commit.tree_id()?.detach();
        ensure!(
            target
                .write_buf(Kind::Commit, &commit.data)
                .map_err(|error| eyre::eyre!("{error}"))?
                == oid,
            "Cargo package commit mismatch: {source}"
        );
        export_tree(&repo, &target, tree, token)?;
        shallow.entry(relative).or_default().insert(rev.clone());
        target.reference(
            format!("refs/heads/locked-{rev}"),
            oid,
            PreviousValue::Any,
            "export locked dependency",
        )?;
    }
    for (relative, revs) in shallow {
        let path = ctx.dir.join(&relative);
        fs::write(
            path.join("shallow"),
            revs.into_iter().collect::<Vec<_>>().join("\n") + "\n",
        )?;
        for entry in walkdir::WalkDir::new(&path) {
            let entry = entry?;
            if entry.file_type().is_file() {
                let rel = cargo_path(entry.path().strip_prefix(ctx.dir)?)?;
                ctx.record(
                    &rel,
                    &fs::read(entry.path())?,
                    "Cargo.lock:exact-git-commits",
                )?;
            }
        }
    }
    Ok(())
}

struct ToolingInputs {
    crates: BTreeMap<(String, String), String>,
    needed: BTreeSet<(String, String)>,
    git: BTreeMap<(String, String), PathBuf>,
    sources: BTreeMap<String, String>,
    main_inventory: BTreeMap<String, String>,
}

fn stage_dependency_skeleton(
    ctx: &mut Context<'_>,
    cli: &str,
    p: &Package,
    has_build_script: bool,
) -> Result<()> {
    let folder = Path::new(&p.manifest_path)
        .parent()
        .ok_or_else(|| eyre::eyre!("Missing package parent"))?;
    for t in &p.targets {
        if t.kind.iter().any(|k| k == "custom-build") {
            continue;
        }
        let rel = cargo_path(Path::new(&t.src_path).strip_prefix(folder)?)?;
        if !ctx.files.contains_key(&format!("deps/{cli}/{rel}")) {
            ctx.write(
                &format!("deps/{cli}/{rel}"),
                if t.kind.iter().any(|k| k == "lib") {
                    b""
                } else {
                    b"fn main() {}\n"
                },
                "dependency-skeleton",
            )?;
        }
    }
    if has_build_script {
        ctx.write(
            &format!("deps/{cli}/build.rs"),
            b"fn main() {}\n",
            "dependency-skeleton",
        )?;
    }
    Ok(())
}

fn stage_cli_inputs(
    ctx: &mut Context<'_>,
    repo: &Path,
    graphs: &[(&str, CargoGraph)],
    token: &CancellationToken,
) -> Result<ToolingInputs> {
    let mut crates = BTreeMap::<(String, String), String>::new();
    let mut needed = BTreeSet::new();
    let mut git = BTreeMap::new();
    let mut sources = BTreeMap::new();
    let mut main_inventory = BTreeMap::new();
    for (cli, graph) in graphs {
        token.bail_if_cancelled()?;
        let prefix = format!("platform/cli/{cli}");
        let inputs = cli_inputs(repo, &prefix)?;
        let lock =
            toml_edit::Document::parse(from_utf8(&inputs[&format!("{prefix}/Cargo.lock")])?)?;
        for entry in lock
            .get("package")
            .and_then(|a| a.as_array_of_tables())
            .ok_or_else(|| eyre::eyre!("Cargo.lock is missing packages"))?
        {
            if entry.get("source").and_then(|v| v.as_str()) == Some(CRATES_IO) {
                let field = |name| {
                    entry
                        .get(name)
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| eyre::eyre!("Missing Cargo.lock {name}"))
                };
                let key = (field("name")?.to_owned(), field("version")?.to_owned());
                let checksum = field("checksum")?.to_owned();
                ensure!(
                    crates
                        .insert(key, checksum.clone())
                        .is_none_or(|old| old == checksum),
                    "Conflicting crate pin"
                );
            }
        }
        for name in ["Cargo.toml", "Cargo.lock"] {
            ctx.write(
                &format!("deps/{cli}/{name}"),
                &inputs[&format!("{prefix}/{name}")],
                "locked-dependency-declaration",
            )?;
        }
        let root = graph.resolve.root.as_deref();
        for p in graph.reachable()? {
            if let Some(source) = &p.source {
                if source == CRATES_IO {
                    needed.insert((p.name.clone(), p.version.clone()));
                } else if source.starts_with("git+") {
                    let (remote, rev) = source
                        .rsplit_once('#')
                        .ok_or_else(|| eyre::eyre!("Cargo Git package lacks commit"))?;
                    git.insert(
                        (remote.to_owned(), rev.to_owned()),
                        PathBuf::from(&p.manifest_path),
                    );
                } else {
                    eyre::bail!("Unsupported Cargo package source: {source}");
                }
            } else {
                ensure!(
                    root == Some(p.id.as_str()),
                    "Uncaptured local Cargo dependency {}",
                    p.name
                );
                stage_dependency_skeleton(
                    ctx,
                    cli,
                    p,
                    inputs.contains_key(&format!("{prefix}/build.rs")),
                )?;
            }
        }
        for (path, data) in inputs {
            ctx.write(&format!("source/{path}"), &data, "current-authored-source")?;
            let digest = ctx.files[&format!("source/{path}")].sha256.clone();
            if *cli == "sfm-propagate-changes" {
                main_inventory.insert(path.clone(), digest.clone());
            }
            sources.insert(path, digest);
        }
    }
    Ok(ToolingInputs {
        crates,
        needed,
        git,
        sources,
        main_inventory,
    })
}

pub(super) fn prepare(
    repo: &Path,
    cargo_home: &Path,
    out: &Path,
    graphs: &[(&str, CargoGraph)],
    base: &str,
    token: &CancellationToken,
) -> Result<ToolingReceipt> {
    fs::create_dir(out)?;
    let mut ctx = Context {
        dir: out,
        bytes: 0,
        files: BTreeMap::new(),
    };
    let ToolingInputs {
        crates,
        needed,
        git,
        sources,
        main_inventory,
    } = stage_cli_inputs(&mut ctx, repo, graphs, token)?;
    for name in ["app.rc", "app.manifest", "main.ico"] {
        let path = format!("platform/cli/sfm-propagate-changes/resources/{name}");
        ctx.write(
            &format!("source/{path}"),
            &read_bounded_input(repo, &path, 16 * 1024 * 1024)?,
            "fixed-build-resource",
        )?;
    }
    let idx = format!("registry/index/{REGISTRY}");
    let cfg = read_bounded_input(cargo_home, &format!("{idx}/config.json"), 64 * 1024)?;
    let values: BTreeMap<String, String> = facet_json::from_slice(&cfg)?;
    ensure!(
        values.len() == 2
            && values.get("dl").map(String::as_str) == Some("https://static.crates.io/crates")
            && values.get("api").map(String::as_str) == Some("https://crates.io"),
        "Unexpected crates.io registry configuration"
    );
    ctx.write(
        &format!("cargo/{idx}/config.json"),
        &cfg,
        "public-crates-io-config",
    )?;
    for name in crates.keys().map(|(name, _)| name).collect::<BTreeSet<_>>() {
        token.bail_if_cancelled()?;
        let path = format!("{idx}/.cache/{}", registry_name(name)?);
        ctx.write(
            &format!("cargo/{path}"),
            &read_bounded_input(cargo_home, &path, 32 * 1024 * 1024)?,
            "locked-registry-package-metadata",
        )?;
    }
    for key in needed {
        token.bail_if_cancelled()?;
        let (name, version) = &key;
        let pin = crates
            .get(&key)
            .ok_or_else(|| eyre::eyre!("Missing locked crate {name} {version}"))?;
        let path = format!("registry/cache/{REGISTRY}/{name}-{version}.crate");
        let bytes = read_bounded_input(cargo_home, &path, 128 * 1024 * 1024)?;
        ctx.write(
            &format!("cargo/{path}"),
            &bytes,
            &format!("Cargo.lock:{pin}"),
        )?;
        ensure!(
            ctx.files[&format!("cargo/{path}")].sha256 == format!("sha256:{pin}"),
            "Locked crate checksum mismatch: {name} {version}"
        );
    }
    export_commits(&mut ctx, cargo_home, &git, token)?;
    ctx.write(
        "Dockerfile",
        dockerfile(base)?.as_bytes(),
        "digest-pinned-local-base",
    )?;
    Ok(ToolingReceipt {
        base_image: base.to_owned(),
        cli_source_identity: sha256(facet_json::to_string(&main_inventory)?.as_bytes()),
        source_files: sources,
        bytes: ctx.bytes,
        files: ctx.files,
        context_prepared: true,
        image_built: false,
        gameplay_validated: false,
    })
}

fn dockerfile(base: &str) -> Result<String> {
    let mut stages = String::new();
    for (cli, label) in [("sfm-propagate-changes", "propagate"), ("sfm", "control")] {
        write!(
            stages,
            r#"FROM {base} AS {label}-deps
SHELL ["/usr/bin/setpriv", "--no-new-privs", "/bin/sh", "-c"]
USER root
COPY --chown=10001:10001 cargo/ /opt/sfm/cargo/
COPY --chown=10001:10001 deps/{cli}/ /tooling-source/platform/cli/{cli}/
ENV CARGO_HOME=/opt/sfm/cargo CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 CARGO_TARGET_DIR=/tmp/{label}-target
USER 10001:10001
WORKDIR /tooling-source/platform/cli/{cli}
RUN test $(df -Pk / | tail -1 | awk '{{print $4}}') -gt 8388608 && cargo build --offline --locked --release --jobs 1 --bin {cli}
FROM {label}-deps AS {label}-binary
COPY --chown=10001:10001 source/platform/cli/{cli}/ /tooling-source/platform/cli/{cli}/
RUN set -eu; find src -type f -exec touch {{}} +; if test -f build.rs; then touch build.rs; fi; cargo build --offline --locked --release --jobs 1 --bin {cli}
"#
        )?;
    }
    write!(
        stages,
        r#"FROM {base} AS tooling-runtime
COPY --from=propagate-binary /tmp/propagate-target/release/sfm-propagate-changes /opt/sfm/cargo/bin/sfm-propagate-changes
COPY --from=control-binary /tmp/control-target/release/sfm /opt/sfm/cargo/bin/sfm
ENV PATH=/opt/sfm/cargo/bin:/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
USER 10001:10001
WORKDIR /tmp
ENTRYPOINT ["/bin/sh"]
"#
    )?;
    Ok(stages)
}
