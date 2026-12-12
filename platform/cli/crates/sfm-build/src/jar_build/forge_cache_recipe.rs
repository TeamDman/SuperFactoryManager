//! Recipe inputs persisted in a build plan and used by Forge cache migration and lookup.
use eyre::OptionExt as _;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use sfm_core::hash::ContentHash;
use sha2::Digest as _;
use sha2::Sha256;
use std::env;

#[derive(Facet)]
pub(crate) struct ForgeCacheRecipePlan {
    pub(crate) minecraft_version: String,
    pub(crate) java: RecipeJava,
    pub(crate) loader_toolchain: RecipeLoader,
    pub(crate) artifacts: Vec<RecipeArtifact>,
    pub(crate) minecraft: RecipeMinecraft,
}

#[derive(Facet)]
pub(crate) struct RecipeJava {
    #[facet(default)]
    pub(crate) home: Option<String>,
    #[facet(default)]
    pub(crate) pin_sha512: Option<String>,
    #[facet(default)]
    pub(crate) execution_identity: Option<String>,
    #[facet(default)]
    pub(crate) java_trust_sha256: Option<String>,
}

#[derive(Facet)]
pub(crate) struct RecipeLoader {
    pub(crate) base_coordinate: String,
}

#[derive(Facet)]
pub(crate) struct RecipeMinecraft {
    pub(crate) version_json: RecipeArtifact,
}

#[derive(Facet)]
pub(crate) struct RecipeArtifact {
    pub(crate) id: String,
    #[facet(default)]
    pub(crate) coordinate: Option<String>,
    #[facet(default, rename = "sha1", alias = "hash")]
    pub(crate) content_hash: Option<String>,
}

pub(crate) const MCP_ARTIFACTS: &[&str] = &[
    "mcp-config",
    "tool-installer-tools-1-2",
    "tool-installer-tools-1-3",
    "tool-forgeflower",
    "tool-mergetool-1-1-5",
    "tool-fart",
    "tool-diffpatch",
];
pub(crate) const FORGE_ARTIFACTS: &[&str] = &[
    "forge-userdev",
    "forge-sources",
    "forge-universal",
    "forge-binarypatcher",
    "tool-access-transformers",
];

/// Maven coordinates identify an artifact across worktrees and projected SFM releases.
pub(crate) fn forge_slot(minecraft: &str, coordinate: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut name = String::from("mc-");
    let parts = [minecraft, env::consts::ARCH, coordinate];
    for (i, part) in parts.into_iter().enumerate() {
        if i > 0 {
            name.push('-');
        }
        for byte in part.bytes() {
            match byte {
                b':' => name.push('+'),
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'_' => {
                    name.push(char::from(byte));
                }
                _ => {
                    name.push('%');
                    name.push(char::from(HEX[usize::from(byte >> 4)]));
                    name.push(char::from(HEX[usize::from(byte & 0x0f)]));
                }
            }
        }
    }
    if name.ends_with('.') {
        name.push('+');
    }
    // Long coordinates still share a bounded directory. Full producer fingerprints
    // in its entries distinguish versions and classifiers, including truncated names.
    if name.len() > 160 {
        name.truncate(150);
        name.push_str("-long-coord");
    }
    name
}

pub(crate) fn valid_store_directory(name: &str) -> bool {
    (name.len() == 64
        && name
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        || (name.starts_with("mc-")
            && name.len() <= 200
            && !name.ends_with('.')
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".%+_-".contains(&b)))
}

impl RecipeJava {
    fn identity(&self) -> Result<&str> {
        let install = self
            .home
            .as_deref()
            .and_then(|p| p.rsplit(['/', '\\']).next())
            .filter(|leaf| leaf.len() == 128 && leaf.bytes().all(|b| b.is_ascii_hexdigit()));
        self.pin_sha512
            .as_deref()
            .map(|v| v.strip_prefix("sha512:").unwrap_or(v))
            .or(install)
            .or(self.execution_identity.as_deref())
            .ok_or_eyre("Forge recipe requires the selected JDK identity")
    }
}

impl ForgeCacheRecipePlan {
    pub(crate) fn remap_recipe(&self, mapping: &ContentHash) -> Result<String> {
        let mut hash = self.transformation("remap")?;
        self.artifacts
            .iter()
            .find(|a| a.id == "tool-specialsource")
            .ok_or_eyre("Forge remap recipe is missing SpecialSource")?
            .append(&mut hash)?;
        field(&mut hash, mapping.to_string().as_bytes());
        Ok(format!("sha256:{:x}", hash.finalize()))
    }

    fn transformation(&self, kind: &str) -> Result<Sha256> {
        let mut hash = Sha256::new();
        let recipe_version = if kind == "forge" {
            "sfm:forge-recipe@4"
        } else {
            "sfm:forge-recipe@2"
        };
        for value in [
            recipe_version,
            kind,
            env::consts::OS,
            env::consts::ARCH,
            self.java.identity()?,
        ] {
            field(&mut hash, value.as_bytes());
        }
        if let Some(trust) = &self.java.java_trust_sha256 {
            field(&mut hash, trust.as_bytes());
        }
        Ok(hash)
    }

    pub(crate) fn fingerprint(
        &self,
        kind: &str,
        access_transformer: Option<&[u8]>,
    ) -> Result<String> {
        ensure!(
            matches!(kind, "mcp" | "forge"),
            "Unknown Forge recipe {kind}"
        );
        let mut hash = self.transformation(kind)?;
        field(&mut hash, self.minecraft_version.as_bytes());
        self.minecraft.version_json.append(&mut hash)?;
        let artifact = |id: &str| self.artifacts.iter().find(|artifact| artifact.id == id);
        let required = |hash: &mut Sha256, id: &str| -> Result<()> {
            artifact(id)
                .ok_or_else(|| eyre::eyre!("Forge recipe is missing {id}"))?
                .append(hash)
        };
        for id in MCP_ARTIFACTS {
            required(&mut hash, id)?;
        }
        if kind == "forge" {
            field(&mut hash, self.loader_toolchain.base_coordinate.as_bytes());
            for id in FORGE_ARTIFACTS {
                required(&mut hash, id)?;
            }
            field(
                &mut hash,
                access_transformer
                    .ok_or_eyre("Forge recipe requires the project's access transformer")?,
            );
            if let Some(parchment) = artifact("parchment-data") {
                parchment.append(&mut hash)?;
            }
        }
        Ok(format!("sha256:{:x}", hash.finalize()))
    }
}

impl RecipeArtifact {
    fn append(&self, hash: &mut Sha256) -> Result<()> {
        field(hash, self.id.as_bytes());
        field(
            hash,
            self.coordinate.as_deref().unwrap_or_default().as_bytes(),
        );
        field(
            hash,
            self.content_hash
                .as_deref()
                .ok_or_else(|| eyre::eyre!("Missing artifact pin for {}", self.id))?
                .as_bytes(),
        );
        Ok(())
    }
}

pub(crate) fn remap_fingerprint(shared_key: &str, coordinate: &str, pin: &str) -> String {
    let mut hash = Sha256::new();
    for value in ["sfm:forge-remap@1", shared_key, coordinate, pin] {
        field(&mut hash, value.as_bytes());
    }
    format!("sha256:{:x}", hash.finalize())
}

fn field(hash: &mut Sha256, bytes: &[u8]) {
    hash.update((bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sfm_core::hash::ContentHashAlgorithm;

    #[test]
    fn unrelated_pins_do_not_rebuild_forge_and_remaps_bind_the_consumed_jar() -> Result<()> {
        let pin = |id: &str| RecipeArtifact {
            id: id.to_owned(),
            coordinate: None,
            content_hash: Some("first".to_owned()),
        };
        let mut recipe = ForgeCacheRecipePlan {
            minecraft_version: "1.19.2".to_owned(),
            java: RecipeJava {
                home: None,
                pin_sha512: Some("jdk".to_owned()),
                execution_identity: None,
                java_trust_sha256: None,
            },
            loader_toolchain: RecipeLoader {
                base_coordinate: "forge".to_owned(),
            },
            minecraft: RecipeMinecraft {
                version_json: pin("version"),
            },
            artifacts: MCP_ARTIFACTS
                .iter()
                .chain(FORGE_ARTIFACTS)
                .map(|id| pin(id))
                .collect(),
        };
        recipe.artifacts.push(pin("tool-specialsource"));
        let forge = recipe.fingerprint("forge", Some(b"original AT"))?;
        let mapping = ContentHash::from_bytes(b"tsrg", ContentHashAlgorithm::Blake3);
        let other = ContentHash::from_bytes(b"changed mapping", ContentHashAlgorithm::Blake3);
        let remap = recipe.remap_recipe(&mapping)?;
        let mcp = recipe.fingerprint("mcp", None)?;
        recipe.loader_toolchain.base_coordinate = "other loader".into();
        assert_eq!(mcp, recipe.fingerprint("mcp", None)?);
        assert_eq!(remap, recipe.remap_recipe(&mapping)?);
        assert_ne!(forge, recipe.fingerprint("forge", Some(b"original AT"))?);
        assert_ne!(remap, recipe.remap_recipe(&other)?);
        recipe.loader_toolchain.base_coordinate = "forge".into();
        recipe.artifacts.push(pin("unrelated-mod"));
        assert_eq!(forge, recipe.fingerprint("forge", Some(b"original AT"))?);
        assert_ne!(forge, recipe.fingerprint("forge", Some(b"new AT"))?);
        recipe
            .artifacts
            .iter_mut()
            .find(|pin| pin.id == "tool-specialsource")
            .unwrap()
            .content_hash = Some("second".to_owned());
        assert_ne!(remap, recipe.remap_recipe(&mapping)?);
        assert_eq!(forge, recipe.fingerprint("forge", Some(b"original AT"))?);
        assert_ne!(
            remap_fingerprint(&remap, "mod:example:1", "first"),
            remap_fingerprint(&remap, "mod:example:1", "second")
        );
        Ok(())
    }
}
