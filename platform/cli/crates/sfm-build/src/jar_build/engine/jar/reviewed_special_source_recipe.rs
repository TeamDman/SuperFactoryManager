#[cfg(test)]
use super::specialsource_launch::SPECIALSOURCE_RELEASE_120_KEY;
#[cfg(test)]
use super::specialsource_launch::SPECIALSOURCE_RELEASE_120_RECIPE;
#[cfg(test)]
use super::specialsource_launch::SPECIALSOURCE_RELEASE_1192_KEY;
#[cfg(test)]
use super::specialsource_launch::SPECIALSOURCE_RELEASE_1192_RECIPE;
#[cfg(test)]
use super::specialsource_launch::SPECIALSOURCE_RELEASE_1194_KEY;
#[cfg(test)]
use super::specialsource_launch::SPECIALSOURCE_RELEASE_1194_RECIPE;
#[cfg(test)]
use super::specialsource_launch::SPECIALSOURCE_RELEASE_1201_KEY;
#[cfg(test)]
use super::specialsource_launch::SPECIALSOURCE_RELEASE_1201_RECIPE;
#[cfg(test)]
use crate::jar_build::engine::model::LoaderToolchainKind;
#[cfg(test)]
use crate::source_projection;
#[cfg(test)]
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;

#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::jar_build::engine) struct ReviewedSpecialSourceRecipe {
    pub(in crate::jar_build::engine) projection_key: &'static str,
    pub(in crate::jar_build::engine) target: &'static str,
    pub(in crate::jar_build::engine) recipe_id: &'static str,
    pub(in crate::jar_build::engine) failure_context: &'static str,
}

#[cfg(test)]
impl ReviewedSpecialSourceRecipe {
    pub(in crate::jar_build::engine) fn loader_kind(self) -> LoaderToolchainKind {
        if self.projection_key == SPECIALSOURCE_RELEASE_1201_KEY {
            LoaderToolchainKind::ForgeGradleNeoForgeGroup
        } else {
            LoaderToolchainKind::ForgeGradleForge
        }
    }

    pub(in crate::jar_build::engine) fn mapping_path(self, cache: &Path) -> PathBuf {
        cache.join(format!(
            "forge/{}/mappings/srg_to_official.tsrg",
            self.target
        ))
    }
}

#[cfg(test)]
pub(in crate::jar_build::engine) fn reviewed_specialsource_recipe(
    key: &str,
) -> Option<ReviewedSpecialSourceRecipe> {
    match key {
        SPECIALSOURCE_RELEASE_1192_KEY => Some(ReviewedSpecialSourceRecipe {
            projection_key: SPECIALSOURCE_RELEASE_1192_KEY,
            target: "1.19.2",
            recipe_id: SPECIALSOURCE_RELEASE_1192_RECIPE,
            failure_context: "Failed reviewed original1192 SpecialSource launch",
        }),
        SPECIALSOURCE_RELEASE_1194_KEY => Some(ReviewedSpecialSourceRecipe {
            projection_key: SPECIALSOURCE_RELEASE_1194_KEY,
            target: "1.19.4",
            recipe_id: SPECIALSOURCE_RELEASE_1194_RECIPE,
            failure_context: "Failed reviewed original1194 SpecialSource launch",
        }),
        SPECIALSOURCE_RELEASE_120_KEY => Some(ReviewedSpecialSourceRecipe {
            projection_key: SPECIALSOURCE_RELEASE_120_KEY,
            target: "1.20",
            recipe_id: SPECIALSOURCE_RELEASE_120_RECIPE,
            failure_context: "Failed reviewed original120 SpecialSource launch",
        }),
        SPECIALSOURCE_RELEASE_1201_KEY => Some(ReviewedSpecialSourceRecipe {
            projection_key: SPECIALSOURCE_RELEASE_1201_KEY,
            target: "1.20.1",
            recipe_id: SPECIALSOURCE_RELEASE_1201_RECIPE,
            failure_context: "Failed reviewed original1201 SpecialSource launch",
        }),
        _ => None,
    }
}

#[cfg(test)]
pub(in crate::jar_build::engine) fn reviewed_specialsource_project_recipe(
    ownership: &source_projection::catalog_owned_project::CatalogOwnedProjectReceipt,
) -> Option<ReviewedSpecialSourceRecipe> {
    use crate::source_projection::projection_environment::ProjectionEnvironment;

    if ownership.environment != ProjectionEnvironment::Release {
        return None;
    }
    // A catalog key names an output directory, not a recipe or feature set.
    // The caller checks the recipe, SDK and selected tool bytes.
    let key = match ownership.target_id.as_str() {
        "1.19.2" => SPECIALSOURCE_RELEASE_1192_KEY,
        "1.19.4" => SPECIALSOURCE_RELEASE_1194_KEY,
        "1.20" => SPECIALSOURCE_RELEASE_120_KEY,
        "1.20.1" => SPECIALSOURCE_RELEASE_1201_KEY,
        _ => return None,
    };
    reviewed_specialsource_recipe(key)
}

#[cfg(test)]
pub(in crate::jar_build::engine) fn require_reviewed_specialsource_identity(
    recipe: ReviewedSpecialSourceRecipe,
    ownership: &source_projection::catalog_owned_project::CatalogOwnedProjectReceipt,
    plan_minecraft_version: &str,
    plan_loader: &LoaderToolchainKind,
    released_recipe_id: &str,
    sdk_compiler_major: (u32, u32),
) -> eyre::Result<()> {
    source_projection::ProjectionName::validate(&ownership.projection_key)?;
    eyre::ensure!(
        ownership.project_dir
            == format!(
                "{}/{}",
                source_projection::projection_definitions::PROJECTIONS_DIR,
                ownership.projection_key
            )
            && ownership.environment
                == source_projection::projection_environment::ProjectionEnvironment::Release
            && ownership.target_id == recipe.target
            && ownership.minecraft_version == recipe.target
            && plan_minecraft_version == recipe.target
            && *plan_loader == recipe.loader_kind()
            && released_recipe_id == recipe.recipe_id
            && sdk_compiler_major == (17, 17),
        "reviewed SpecialSource launch requires the exact original released{} Compile recipe",
        recipe.target
    );
    Ok(())
}
