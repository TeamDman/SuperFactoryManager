//! Compare the 4.35.0 recipe migration with its tracked release control.
use crate::cancellation::CancellationToken;
use crate::cli::output::CliOutput;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use facet_value::Value;
use figue as args;
use regex::Regex;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use walkdir::WalkDir;

#[derive(Debug, Facet)]
pub struct RecipeNamespacesArgs {
    #[facet(args::named)]
    pub repo_root: PathBuf,
}

const NAMES: &[&str] = &[
    "disk_reset",
    "label_gun_reset",
    "tough_cable_horizontal",
    "tough_cable_vertical",
    "tough_fancy_cable_horizontal",
    "tunnelled_cable_horizontal",
    "tunnelled_cable_vertical",
    "tunnelled_fancy_cable_horizontal",
    "tunnelled_fancy_cable_vertical",
    "tunnelled_manager_horizontal",
    "tunnelled_manager_vertical",
    "uncraft_tunnelled_manager",
];
const EXTRA: &[&str] = &["fancy_to_cable", "tough_to_cable", "tough_fancy_to_fancy"];
const DATA: &str = "src/generated/resources/data";
const GENERATOR: &str = "src/datagen/java/ca/teamdman/sfm/datagen/SFMRecipesDatagen.java";
const CHANGELOG: &str = "src/main/resources/assets/sfm/template_programs/changelog.sfml";

impl RecipeNamespacesArgs {
    #[tracing::instrument(skip_all, name = "verify_recipe_namespaces")]
    pub(super) fn invoke(
        &self,
        invocation: &Path,
        cancel: &CancellationToken,
    ) -> Result<CliOutput> {
        let catalog = CoreCatalog::load(&self.repo_root, invocation)?;
        let save = Regex::new(r#"\.save\(writer, "([a-z_]+)"\);"#)?;
        let reset = Regex::new(
            r"(?:BuiltInRegistries\.RECIPE_SERIALIZER\.getKey\(SFMRecipeSerializers\.(DISK_RESET|LABEL_GUN_RESET)\.get\(\)\)\.getPath\(\)|SFMRecipeSerializers\.(DISK_RESET|LABEL_GUN_RESET)\.getPath\(\))",
        )?;
        let compared: Vec<usize> = SUPPORTED_TARGETS.iter().map(|(target, upstream)| -> Result<_> {
            cancel.bail_if_cancelled()?;
            let _span = tracing::info_span!("verify_recipe_target", target).entered();
            let root = |family: &str| -> Result<PathBuf> {
                let key = format!("{family}/mc-{target}");
                Ok(catalog.repo_root.join(catalog.catalog.project_dir(&key)?))
            };
            let old = root("sfm-4.34.0")?;
            let new = root("sfm-4.35.0")?;
            for (version, tree, enabled) in [("4.34.0", &old, false), ("4.35.0", &new, true)] {
                let entry = catalog.catalog.entry(&format!("sfm-{version}/mc-{target}"))?;
                ensure!(entry.minecraft_version == *upstream && entry.mod_version.to_string() == version
                    && entry.environment == crate::source_projection::projection_environment::ProjectionEnvironment::Release
                    && entry.features.iter().any(|f| f == "recipe_namespace") == enabled, "{target}: release catalog mismatch");
                let props = fs::read_to_string(tree.join("gradle.properties"))?;
                ensure!(props.lines().filter_map(|l| l.strip_prefix("mod_version=")).eq([version]), "{target}: mod_version mismatch");
            }
            let input = text(&old.join(GENERATOR))?;
            let qualified = save.replace_all(&input, r#".save(writer, "sfm:$1");"#);
            let qualified = reset.replace_all(&qualified, |m: &regex::Captures<'_>| if m[0].contains("DISK_RESET") {r#""sfm:disk_reset""#} else {r#""sfm:label_gun_reset""#});
            let generator = text(&new.join(GENERATOR))?;
            ensure!(generator == qualified && !generator.contains("{%"), "{target}: datagen changed beyond the recipe IDs");
            let regression = root("sfm-4.35.0-extended")?.join("src/test/java/ca/teamdman/sfm/test/Issue621RecipeNamespaceTests.java");
            ensure!(!text(&regression)?.contains("{%"), "{target}: unrendered recipe test");
            let notes = text(&new.join(CHANGELOG))?;
            let notes: BTreeSet<_> = notes.lines().skip_while(|l| *l != "---- 4.35.0 ----").skip(1).take_while(|l| !l.starts_with("---- ")).collect();
            for required in [
                "-- Fix SFM recipe IDs and their advancement references using the minecraft namespace (#621, #527).",
                "-- Named crafting and reset recipes now use sfm: IDs. Recipe ingredients and results are unchanged.",
                "-- Datapacks and commands referencing the old minecraft: IDs must switch to sfm: (#527, #621).",
                "-- Move recipe overrides to data/sfm; previously unlocked recipes with changed IDs may need unlocking again.",
            ] { ensure!(notes.contains(required), "{target}: missing changelog entry {required}"); }
            compare_resources(target, &old, &new).wrap_err_with(|| format!("recipe migration for {target}"))
        }).collect::<Result<_>>()?;
        #[derive(Facet)]
        struct Report {
            targets: usize,
            resource_pairs: usize,
        }
        Ok(CliOutput::facet(Report {
            targets: compared.len(),
            resource_pairs: compared.iter().sum(),
        }))
    }
}

fn text(path: &Path) -> Result<String> {
    Ok(fs::read_to_string(path)
        .wrap_err_with(|| path.display().to_string())?
        .replace("\r\n", "\n"))
}

fn paths(project: &Path) -> Result<BTreeSet<String>> {
    let mut paths = BTreeSet::new();
    for entry in WalkDir::new(project.join("src"))
        .into_iter()
        .filter_entry(|e| {
            let depth = e.depth();
            let name = e.file_name().to_str().unwrap_or("");
            match depth {
                2 => name == "resources",
                3 => name == "data",
                5 => matches!(name, "recipe" | "recipes" | "advancement" | "advancements"),
                _ => true,
            }
        })
    {
        let entry = entry?;
        if entry.depth() > 5 && entry.file_type().is_file() {
            paths.insert(
                entry
                    .path()
                    .strip_prefix(project)?
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
    Ok(paths)
}

fn field<'a>(value: &'a Value, parts: &[&str]) -> Result<&'a Value> {
    parts.iter().try_fold(value, |v, k| {
        v.as_object()
            .and_then(|o| o.get(k))
            .ok_or_else(|| eyre::eyre!("missing field {k}"))
    })
}

fn compare_resources(target: &str, old: &Path, new: &Path) -> Result<usize> {
    let (recipes, advancements) = if matches!(target, "1.21.0" | "1.21.1" | "26.1.2") {
        ("recipe", "advancement")
    } else {
        ("recipes", "advancements")
    };
    let category = if target == "1.19.2" { "sfm" } else { "misc" };
    let mut moves = BTreeMap::new();
    for name in NAMES
        .iter()
        .chain(EXTRA.iter().filter(|_| target == "26.1.2"))
    {
        moves.insert(
            format!("{DATA}/minecraft/{recipes}/{name}.json"),
            (*name, false),
        );
        if !name.ends_with("_reset") {
            moves.insert(
                format!("{DATA}/minecraft/{advancements}/recipes/{category}/{name}.json"),
                (*name, true),
            );
        }
    }
    let before = paths(old)?;
    let after = paths(new)?;
    ensure!(
        moves.keys().all(|p| before.contains(p)),
        "baseline is missing a reviewed move"
    );
    let mut expected = BTreeSet::new();
    for path in &before {
        let dest = if moves.contains_key(path) {
            path.replacen("/minecraft/", "/sfm/", 1)
        } else {
            path.clone()
        };
        ensure!(
            expected.insert(dest.clone()) && after.contains(&dest),
            "missing or colliding output {dest}"
        );
        let a = fs::read(old.join(path))?;
        let b = fs::read(new.join(&dest))?;
        match moves.get(path) {
            Some((name, true)) => {
                let old_id = format!("minecraft:{name}");
                let id = format!("sfm:{name}");
                let mut baseline: Value = facet_json::from_slice(&a)?;
                let candidate: Value = facet_json::from_slice(&b)?;
                let criterion = ["criteria", "has_the_recipe", "conditions", "recipe"];
                ensure!(
                    field(&baseline, &criterion)?
                        .as_string()
                        .is_some_and(|s| s.as_str() == old_id),
                    "unexpected baseline criterion in {path}"
                );
                let mut field_mut = &mut baseline;
                for k in criterion {
                    field_mut = field_mut
                        .as_object_mut()
                        .and_then(|o| o.get_mut(k))
                        .ok_or_else(|| eyre::eyre!("missing {k} in {path}"))?;
                }
                *field_mut = id.clone().into();
                let rewards = baseline
                    .as_object_mut()
                    .and_then(|o| o.get_mut("rewards"))
                    .and_then(Value::as_object_mut)
                    .and_then(|o| o.get_mut("recipes"))
                    .and_then(Value::as_array_mut)
                    .ok_or_else(|| eyre::eyre!("missing rewards in {path}"))?;
                ensure!(
                    rewards.as_slice() == [Value::from(old_id)],
                    "unexpected baseline rewards in {path}"
                );
                *rewards
                    .get_mut(0)
                    .ok_or_else(|| eyre::eyre!("empty rewards"))? = id.into();
                ensure!(
                    baseline == candidate
                        && field(&candidate, &["parent"])?
                            == &Value::from("minecraft:recipes/root")
                        && field(&candidate, &["criteria", "has_the_recipe", "trigger"])?
                            == &Value::from("minecraft:recipe_unlocked"),
                    "unexpected advancement change in {dest}"
                );
            }
            other => {
                ensure!(a == b, "resource bytes changed: {dest}");
                if let Some((name, false)) = other {
                    let recipe: Value = facet_json::from_slice(&b)?;
                    let kind = field(&recipe, &["type"])?
                        .as_string()
                        .ok_or_else(|| eyre::eyre!("invalid recipe type in {dest}"))?
                        .as_str();
                    ensure!(
                        if name.ends_with("_reset") {
                            kind == format!("sfm:{name}")
                        } else {
                            kind.starts_with("minecraft:")
                        },
                        "wrong recipe type in {dest}"
                    );
                }
            }
        }
    }
    ensure!(expected == after, "unexpected recipe or advancement path");
    ensure!(
        !after.iter().any(|p| p
            .strip_prefix(&format!("{DATA}/minecraft/{recipes}/"))
            .is_some_and(|s| !s.contains('/') && s.ends_with(".json"))),
        "stale recipe in minecraft namespace"
    );
    Ok(before.len())
}
