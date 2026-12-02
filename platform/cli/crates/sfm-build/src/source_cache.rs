use crate::jar_build::hash::ContentHash;
use crate::jar_build::hash::ContentHashAlgorithm;
use std::path::Path;
use std::path::PathBuf;

const SOURCE_CACHE_ROOT: &str = "$sfm-cache/sources";

pub struct MavenSourcePaths {
    pub archive: PathBuf,
    pub tree: PathBuf,
}

pub struct GitSourcePaths {
    pub repository: PathBuf,
    pub tree: PathBuf,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JdkSourcePaths {
    pub tree: PathBuf,
    pub label: String,
}

pub struct SourceCacheLayout;

impl SourceCacheLayout {
    #[must_use]
    pub fn maven(coordinate: &str, source_hash: ContentHash) -> MavenSourcePaths {
        let root = PathBuf::from(SOURCE_CACHE_ROOT)
            .join("maven")
            .join(named_segments(coordinate.split(':')))
            .join(source_hash.hex());
        MavenSourcePaths {
            archive: root.join("sources.jar"),
            tree: root.join("tree"),
        }
    }

    #[must_use]
    pub fn git_checkout_key(remote_url: &str, commit: &str) -> PathBuf {
        remote_path(remote_url).join(named_key(commit))
    }

    #[must_use]
    pub fn git(remote_url: &str, commit: &str) -> GitSourcePaths {
        let remote_key = remote_path(remote_url);
        GitSourcePaths {
            repository: PathBuf::from(SOURCE_CACHE_ROOT)
                .join("git/repositories")
                .join(remote_key.with_added_extension("git")),
            tree: PathBuf::from(SOURCE_CACHE_ROOT)
                .join("git/trees")
                .join(remote_key)
                .join(named_key(commit)),
        }
    }

    #[must_use]
    pub fn decompiled(binary_hash: ContentHash, decompiler_fingerprint: &str) -> PathBuf {
        PathBuf::from(SOURCE_CACHE_ROOT)
            .join("decompiled")
            .join(binary_hash.hex())
            .join(named_key(decompiler_fingerprint))
            .join("tree")
    }

    #[must_use]
    pub fn platform(minecraft_version: &str, pipeline_fingerprint: &str) -> PathBuf {
        PathBuf::from(SOURCE_CACHE_ROOT)
            .join("platform")
            .join(named_key(minecraft_version))
            .join(named_key(pipeline_fingerprint))
            .join("tree")
    }

    /// Return the portable, content-addressed source-stub location for the
    /// libraries authenticated by one exact Minecraft version JSON.
    #[must_use]
    pub fn minecraft_classfile_stubs(
        minecraft_version: &str,
        version_json_hash: ContentHash,
        generator_fingerprint: &str,
    ) -> PathBuf {
        PathBuf::from(SOURCE_CACHE_ROOT)
            .join("classfile-stubs/minecraft")
            .join(named_key(minecraft_version))
            .join(version_json_hash.hex())
            .join(named_key(generator_fingerprint))
            .join("tree")
    }

    pub fn pinned_jdk(
        major: u32,
        vendor: &str,
        flavor: &str,
        version: &str,
        build: &str,
        platform: &str,
    ) -> JdkSourcePaths {
        let label = [vendor, flavor, version, build, platform]
            .map(jdk_component)
            .join("+");
        JdkSourcePaths {
            tree: PathBuf::from(SOURCE_CACHE_ROOT)
                .join("jdk")
                .join(format!("java-{major}"))
                .join(&label)
                .join("tree"),
            label,
        }
    }

    #[must_use]
    pub fn installed_jdk(major: u32, version_output: &str, home: &Path) -> JdkSourcePaths {
        let version = version_output.split('"').nth(1).unwrap_or("installed");
        let runtime = version_output
            .lines()
            .find_map(|line| line.split_once("(build ")?.1.split([',', ')']).next())
            .unwrap_or(version);
        let label = format!("installed-{}", jdk_component(runtime));
        let mut tree = PathBuf::from(SOURCE_CACHE_ROOT)
            .join("jdk")
            .join(format!("java-{major}"))
            .join(&label);
        // Distinct custom installations can report identical version strings.
        for component in home.components() {
            tree.push(format!(
                "home-{}",
                jdk_component(component.as_os_str().as_encoded_bytes())
            ));
        }
        JdkSourcePaths {
            tree: tree.join("tree"),
            label,
        }
    }
}

fn jdk_component(value: impl AsRef<[u8]>) -> String {
    let mut component = String::new();
    for &byte in value.as_ref() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.') {
            component.push(char::from(byte));
        } else {
            push_percent_encoded(&mut component, byte);
        }
    }
    component
}

fn push_percent_encoded(output: &mut String, byte: u8) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    output.push('%');
    output.push(char::from(HEX[usize::from(byte >> 4)]));
    output.push(char::from(HEX[usize::from(byte & 0x0f)]));
}

fn named_segments<'a>(parts: impl Iterator<Item = &'a str>) -> PathBuf {
    parts.map(named_key).collect()
}

fn remote_path(remote: &str) -> PathBuf {
    named_segments(remote.strip_prefix("https://").unwrap_or(remote).split('/'))
}

/// Preserve distinct case-sensitive identifiers even on a case-insensitive filesystem.
fn named_key(value: &str) -> PathBuf {
    let mut encoded = String::new();
    let device = value
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (device.len() == 4
            && (device.starts_with("COM") || device.starts_with("LPT"))
            && device.as_bytes()[3].is_ascii_digit());
    for (index, byte) in value.bytes().enumerate() {
        if index == 0 && reserved {
            push_percent_encoded(&mut encoded, byte);
        } else if byte.is_ascii_uppercase() {
            encoded.push('~');
            encoded.push(char::from(byte));
        } else if byte.is_ascii_lowercase()
            || byte.is_ascii_digit()
            || matches!(byte, b'-' | b'_')
            || (byte == b'.' && index + 1 < value.len())
        {
            encoded.push(char::from(byte));
        } else {
            push_percent_encoded(&mut encoded, byte);
        }
    }
    if encoded.is_empty() {
        encoded.push('%');
    }
    // A URL or fingerprint may exceed a filesystem's 255-byte component limit.
    let mut path = PathBuf::new();
    let mut rest = encoded.as_str();
    while rest.len() > 160 {
        let (first, tail) = rest.split_at(160);
        path.push(format!("!{first}"));
        rest = tail;
    }
    path.push(rest);
    path
}

fn decode_key(encoded: &str) -> Option<String> {
    if encoded == "%" {
        return Some(String::new());
    }
    let mut bytes = Vec::new();
    let mut rest = encoded;
    while let Some((&byte, tail)) = rest.as_bytes().split_first() {
        match byte {
            b'%' => {
                bytes.push(u8::from_str_radix(rest.get(1..3)?, 16).ok()?);
                rest = rest.get(3..)?;
            }
            b'~' => {
                let &upper = tail.first()?;
                if !upper.is_ascii_uppercase() {
                    return None;
                }
                bytes.push(upper);
                rest = rest.get(2..)?;
            }
            _ => {
                bytes.push(byte);
                rest = rest.get(1..)?;
            }
        }
    }
    String::from_utf8(bytes).ok()
}

fn legacy_cache_path(relative: &Path) -> Option<PathBuf> {
    let mut parts = Vec::new();
    let mut key = String::new();
    for part in relative {
        let segment = part.to_str()?;
        if let Some(continued) = segment.strip_prefix('!') {
            key.push_str(continued);
        } else {
            key.push_str(segment);
            parts.push(decode_key(&key)?);
            key.clear();
        }
    }
    if !key.is_empty() {
        return None;
    }
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let root = PathBuf::from("sources");
    let digest = |value: &str| value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit());
    match parts.as_slice() {
        [
            "sources",
            "maven",
            coordinate @ ..,
            sha,
            leaf @ ("tree" | "sources.jar"),
        ] if coordinate.len() >= 3 && digest(sha) => Some(
            root.join("maven")
                .join(legacy_key(&coordinate.join(":")))
                .join(sha)
                .join(leaf),
        ),
        ["sources", "git", "repositories", host, repository @ ..] if !repository.is_empty() => {
            let path = repository.join("/");
            let repository = path.strip_suffix(".git")?;
            let remote = format!("https://{host}/{repository}");
            Some(
                root.join("git/repositories")
                    .join(format!("{}.git", legacy_key(&remote))),
            )
        }
        ["sources", "git", "trees", host, repository @ .., commit] if !repository.is_empty() => {
            let remote = format!("https://{host}/{}", repository.join("/"));
            Some(
                root.join("git/trees")
                    .join(legacy_key(&remote))
                    .join(legacy_key(commit)),
            )
        }
        ["sources", "decompiled", binary, fingerprint, "tree"] if digest(binary) => Some(
            root.join("decompiled")
                .join(binary)
                .join(legacy_key(fingerprint))
                .join("tree"),
        ),
        ["sources", "platform", mc, pipeline, "tree"] => Some(
            root.join("platform")
                .join(legacy_key(mc))
                .join(legacy_key(pipeline))
                .join("tree"),
        ),
        [
            "sources",
            "classfile-stubs",
            "minecraft",
            mc,
            version_hash,
            generator,
            "tree",
        ] if digest(version_hash) => Some(
            root.join("classfile-stubs/minecraft")
                .join(legacy_key(mc))
                .join(version_hash)
                .join(legacy_key(generator))
                .join("tree"),
        ),
        [
            prefix @ ("source-builds-gix" | "sfm-source-builds"),
            host,
            repository @ ..,
            commit,
        ] if !repository.is_empty() => {
            let remote = format!("https://{host}/{}", repository.join("/"));
            let legacy = ContentHash::from_bytes(
                format!("{remote}\n{commit}").as_bytes(),
                ContentHashAlgorithm::Blake3,
            );
            Some(PathBuf::from(prefix).join(legacy.hex()))
        }
        _ => None,
    }
}

/// Portable paths stay the same across machines. Only the local reader selects an older entry.
pub(crate) fn local_cache_path(root: &Path, relative: &Path) -> eyre::Result<PathBuf> {
    let named = root.join(relative);
    if !(relative.starts_with("sources")
        || relative.starts_with("source-builds-gix")
        || relative.starts_with("sfm-source-builds"))
        || relative.starts_with("sources/jdk")
        || named.try_exists()?
    {
        return Ok(named);
    }
    if let Some(legacy) = legacy_cache_path(relative) {
        let legacy = root.join(legacy);
        if legacy.try_exists()? {
            return Ok(legacy);
        }
    }
    Ok(named)
}

// Only used when an installation predates named source locations.
fn legacy_key(value: &str) -> String {
    let readable = value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>();
    let readable = readable
        .trim_matches('-')
        .chars()
        .take(48)
        .collect::<String>();
    let hash = ContentHash::from_bytes(value.as_bytes(), ContentHashAlgorithm::Blake3);
    if readable.is_empty() {
        hash.short_hex(16)
    } else {
        format!("{readable}-{}", hash.short_hex(16))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn paths_are_portable_stable_and_content_addressed() {
        let source_hash = ContentHash::from_bytes(b"sources", ContentHashAlgorithm::Blake3);
        let maven = SourceCacheLayout::maven(
            "org.squiddev:cc-tweaked-1.19.2:1.101.3:sources",
            source_hash,
        );
        assert!(maven.archive.starts_with(SOURCE_CACHE_ROOT));
        assert_eq!(maven.archive.file_name().unwrap(), "sources.jar");
        assert_eq!(maven.tree.file_name().unwrap(), "tree");
        assert!(!maven.archive.is_absolute());

        let first = SourceCacheLayout::git("https://github.com/cc-tweaked/CC-Tweaked.git", "abc");
        let repeated =
            SourceCacheLayout::git("https://github.com/cc-tweaked/CC-Tweaked.git", "abc");
        let other_revision =
            SourceCacheLayout::git("https://github.com/cc-tweaked/CC-Tweaked.git", "def");
        assert_eq!(first.repository, repeated.repository);
        assert_eq!(first.tree, repeated.tree);
        assert_eq!(first.repository, other_revision.repository);
        assert_ne!(first.tree, other_revision.tree);
        assert!(!first.repository.is_absolute());
        assert!(!first.tree.is_absolute());

        let jdk =
            SourceCacheLayout::pinned_jdk(17, "JetBrains", "jbrsdk", "17.0.14", "b1", "linux-x64");
        assert!(jdk.tree.starts_with(SOURCE_CACHE_ROOT));
        assert_eq!(jdk.tree.file_name().unwrap(), "tree");
        assert!(!jdk.tree.is_absolute());

        let stubs = SourceCacheLayout::minecraft_classfile_stubs(
            "1.19.2",
            source_hash,
            "sfm.minecraft-classfile-type-stubs/1",
        );
        assert!(stubs.starts_with(SOURCE_CACHE_ROOT));
        assert_eq!(stubs.file_name().unwrap(), "tree");
        assert!(!stubs.is_absolute());
    }

    #[test]
    fn named_source_paths_find_existing_cache_entries_without_changing_locked_paths()
    -> eyre::Result<()> {
        let cache = tempfile::tempdir()?;
        let remote = "https://example.test/Mods/Widget";
        let commit = "2a4b63a66752b3fe6d4003580d40c0115389f659";
        let coordinate = "org.example:widget:2.1:sources";
        let hash = ContentHash::from_bytes(b"source archive", ContentHashAlgorithm::Blake3);
        let fingerprint = "generator/2";
        let git = SourceCacheLayout::git(remote, commit);
        let maven = SourceCacheLayout::maven(coordinate, hash);
        assert_eq!(
            maven
                .archive
                .strip_prefix(SOURCE_CACHE_ROOT)?
                .parent()
                .unwrap()
                .parent()
                .unwrap(),
            Path::new("maven/org.example/widget/2.1/sources")
        );
        assert!(
            git.tree
                .ends_with(Path::new("example.test/~Mods/~Widget").join(commit))
        );
        let source = Path::new("sources");
        let legacy_git = legacy_key(remote);
        let legacy_checkout = ContentHash::from_bytes(
            format!("{remote}\n{commit}").as_bytes(),
            ContentHashAlgorithm::Blake3,
        );
        for (portable, old) in [
            (
                maven.archive,
                source
                    .join("maven")
                    .join(legacy_key(coordinate))
                    .join(hash.hex())
                    .join("sources.jar"),
            ),
            (
                git.repository,
                source
                    .join("git/repositories")
                    .join(format!("{legacy_git}.git")),
            ),
            (
                git.tree,
                source
                    .join("git/trees")
                    .join(&legacy_git)
                    .join(legacy_key(commit)),
            ),
            (
                SourceCacheLayout::decompiled(hash, fingerprint),
                source
                    .join("decompiled")
                    .join(hash.hex())
                    .join(legacy_key(fingerprint))
                    .join("tree"),
            ),
            (
                SourceCacheLayout::platform("1.19.2", fingerprint),
                source
                    .join("platform")
                    .join(legacy_key("1.19.2"))
                    .join(legacy_key(fingerprint))
                    .join("tree"),
            ),
            (
                SourceCacheLayout::minecraft_classfile_stubs("1.19.2", hash, fingerprint),
                source
                    .join("classfile-stubs/minecraft")
                    .join(legacy_key("1.19.2"))
                    .join(hash.hex())
                    .join(legacy_key(fingerprint))
                    .join("tree"),
            ),
            (
                Path::new("$sfm-cache/source-builds-gix")
                    .join(SourceCacheLayout::git_checkout_key(remote, commit)),
                Path::new("source-builds-gix").join(legacy_checkout.hex()),
            ),
        ] {
            let relative = portable.strip_prefix("$sfm-cache")?;
            let named = cache.path().join(relative);
            assert_eq!(local_cache_path(cache.path(), relative)?, named);
            let old = cache.path().join(old);
            fs::create_dir_all(&old)?;
            assert_eq!(local_cache_path(cache.path(), relative)?, old);
            fs::create_dir_all(&named)?;
            assert_eq!(local_cache_path(cache.path(), relative)?, named);
        }
        Ok(())
    }

    #[test]
    fn cache_identifiers_preserve_case_and_stay_bounded() {
        for name in ["NUL", "con.", ".", "..", "/", "%", "~X", "!split", ""] {
            let key = named_key(name);
            assert_eq!(key.components().count(), 1);
            assert_ne!(key, Path::new("."));
            assert_ne!(key, Path::new(".."));
            assert_eq!(decode_key(key.to_str().unwrap()).as_deref(), Some(name));
        }
        assert_ne!(
            named_key("Ab").to_string_lossy().to_ascii_lowercase(),
            named_key("ab").to_string_lossy()
        );
        let long = "UnusuallyLong".repeat(30);
        let path = SourceCacheLayout::git(&format!("https://host/{long}"), "abc");
        assert!(
            path.repository
                .iter()
                .all(|component| component.len() < 255)
        );
        assert_eq!(
            legacy_cache_path(path.repository.strip_prefix("$sfm-cache").unwrap()),
            Some(Path::new("sources/git/repositories").join(format!(
                "{}.git",
                legacy_key(&format!("https://host/{long}"))
            )))
        );
    }

    #[test]
    fn arbitrary_fingerprints_cannot_create_path_segments() {
        let hash = ContentHash::from_bytes(b"binary", ContentHashAlgorithm::Blake3);
        let path = SourceCacheLayout::decompiled(hash, "../../machine:specific\\fingerprint");
        assert!(path.starts_with(SOURCE_CACHE_ROOT));
        assert!(
            !path
                .components()
                .any(|component| component.as_os_str() == "..")
        );
        assert_eq!(path.file_name().unwrap(), "tree");
    }
}
