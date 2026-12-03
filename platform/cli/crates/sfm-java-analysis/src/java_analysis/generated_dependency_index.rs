//! Bounded, read-only lookup of exact class and member declarations in a generated project's
//! schema-v2/v3/v4 checksum-pinned dependency JARs. Named standalone projects
//! use v4's explicit `gradle` profile, never the superset of disabled artifacts.
//! No branch context or acquisition
//! machinery participates in this path. Existing cache path components are
//! checked for links/reparse points, but this is not a transactional defense
//! against filesystem changes between inspection and opening the JAR.

use super::DependencyJavaSymbolIndexBody;
use super::DiagnosticSeverity;
use super::JavaAnalysisDiagnosticOutput;
use super::JavaSourceSpanOutput;
use super::JavaSymbolDefinitionOutput;
use super::JavaSymbolIdentityOutput;
use super::JavaSymbolKind;
use super::JavaSymbolSelector;
use super::ResolutionConfidence;
use crate::cancellation::CancellationToken;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::hash::ContentHashAlgorithm;
use crate::toolchain_lockfile_schema::parse_document;
use crate::toolchain_lockfile_schema::version::v3::ArtifactLockfileV3;
use eyre::Context as _;
use std::fs;
use std::fs::File;
use std::fs::Metadata;
use std::io;
use std::io::Read;
use std::io::Seek as _;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt as _;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;
use zip::ZipArchive;

const MAX_PINNED_JARS: usize = 128;
const MAX_CLASS_BYTES: u64 = 2 * 1024 * 1024;
const CACHE_PREFIX: &str = "$sfm-cache";

pub struct GeneratedDependencyTypeScan {
    pub body: DependencyJavaSymbolIndexBody,
    pub complete: bool,
}

/// Find one fully-qualified type in checksum-pinned JARs already present in
/// the application cache. Missing/stale pins produce typed diagnostics; no
/// cache files are created or repaired.
/// # Errors
/// Returns an error if the generated dependency index cannot be read or fails its identity checks.
pub fn scan_generated_dependency_type(
    project_root: &Path,
    cache_root: &Path,
    qualified_name: &str,
    cancellation_token: &CancellationToken,
) -> eyre::Result<GeneratedDependencyTypeScan> {
    scan_generated_dependency_symbol(
        project_root,
        cache_root,
        &JavaSymbolSelector::Type {
            owner: qualified_name.to_owned(),
        },
        cancellation_token,
    )
}

/// Resolve only an exact type, field, or method selector. In particular, a
/// method's JVM descriptor is required: overloads are never guessed.
#[expect(
    clippy::too_many_lines,
    reason = "the bounded cache scan validates each pin before emitting a declaration"
)]
/// # Errors
/// Returns an error if the generated dependency index cannot be read or fails its identity checks.
pub fn scan_generated_dependency_symbol(
    project_root: &Path,
    cache_root: &Path,
    selector: &JavaSymbolSelector,
    cancellation_token: &CancellationToken,
) -> eyre::Result<GeneratedDependencyTypeScan> {
    let qualified_name = selector.owner();
    let lock_path = project_root.join("sfm-toolchain.lock.json");
    let input = fs::read_to_string(&lock_path)
        .wrap_err_with(|| format!("Failed to read {}", lock_path.display()))?;
    let pins = read_generated_jar_pins(&input)?;
    let entry_name = format!("{}.class", qualified_name.replace('.', "/"));
    let mut artifacts = pins
        .iter()
        .filter(|artifact| {
            artifact.coordinate.is_some()
                && artifact
                    .cache_path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("jar"))
        })
        .collect::<Vec<_>>();
    artifacts.sort_by(|left, right| {
        (&left.coordinate, &left.cache_path).cmp(&(&right.coordinate, &right.cache_path))
    });
    artifacts.dedup_by(|left, right| left.cache_path == right.cache_path);
    eyre::ensure!(
        artifacts.len() <= MAX_PINNED_JARS,
        "generated dependency lookup exceeds the {MAX_PINNED_JARS}-JAR bound"
    );

    let mut definitions = Vec::new();
    let mut diagnostics = Vec::new();
    let mut complete = true;
    for artifact in artifacts {
        cancellation_token.bail_if_cancelled()?;
        let coordinate = artifact.coordinate.as_deref().unwrap_or("<unknown>");
        let Some(path) = cached_artifact_path(cache_root, &artifact.cache_path) else {
            complete = false;
            diagnostics.push(unavailable(
                coordinate,
                "pin is outside the application cache",
            ));
            continue;
        };
        match cached_path_contains_reparse_point(cache_root, &path) {
            Ok(true) => {
                complete = false;
                diagnostics.push(unavailable(
                    coordinate,
                    "pinned JAR path contains a symlink or reparse point",
                ));
                continue;
            }
            Err(_) => {
                complete = false;
                diagnostics.push(unavailable(
                    coordinate,
                    "pinned JAR path could not be inspected",
                ));
                continue;
            }
            Ok(false) => {}
        }
        if !path.is_file() {
            complete = false;
            diagnostics.push(unavailable(
                coordinate,
                "pinned JAR is absent from the cache",
            ));
            continue;
        }
        // Validate the whole pinned JAR before treating an absent class as a
        // complete negative result. A stale JAR can omit the queried class.
        let mut file = File::open(&path)?;
        let actual = hash_cached_jar(&mut file, artifact.hash.algorithm)?;
        if actual != artifact.hash {
            complete = false;
            diagnostics.push(unavailable(
                coordinate,
                "cached JAR checksum does not match its pin",
            ));
            continue;
        }
        file.rewind()?;
        let Ok(mut archive) = ZipArchive::new(file) else {
            complete = false;
            diagnostics.push(unavailable(coordinate, "cached JAR is invalid"));
            continue;
        };
        let Ok(mut entry) = archive.by_name(&entry_name) else {
            continue;
        };
        if entry.size() > MAX_CLASS_BYTES {
            complete = false;
            diagnostics.push(unavailable(
                coordinate,
                "selected class exceeds the 2 MiB limit",
            ));
            continue;
        }
        let mut bytes = Vec::new();
        (&mut entry)
            .take(MAX_CLASS_BYTES + 1)
            .read_to_end(&mut bytes)?;
        drop(entry);
        drop(archive);
        if bytes.len() as u64 > MAX_CLASS_BYTES {
            complete = false;
            diagnostics.push(unavailable(
                coordinate,
                "selected class exceeds the 2 MiB limit",
            ));
            continue;
        }
        let selected = match selector {
            JavaSymbolSelector::Type { .. } => {
                class_kind(&bytes).map(|kind| vec![class_symbol(qualified_name, kind)])
            }
            JavaSymbolSelector::Field { .. } | JavaSymbolSelector::Method { .. } => {
                class_member_symbols(&bytes, selector).and_then(|mut members| {
                    members.insert(0, class_symbol(qualified_name, class_kind(&bytes)?));
                    Ok(members)
                })
            }
        };
        let Ok(selected) = selected else {
            complete = false;
            diagnostics.push(unavailable(coordinate, "selected classfile is invalid"));
            continue;
        };
        let span = JavaSourceSpanOutput {
            path: format!("dependency/{}/{entry_name}", artifact.hash.hex()),
            source_set: "dependency:generated-classfile".to_owned(),
            source_hash: format!("blake3:{}", blake3::hash(&bytes).to_hex()),
            start_byte: 0,
            end_byte: 0,
            start_line: 1,
            start_column: 1,
            end_line: 1,
            end_column: 1,
        };
        definitions.extend(
            selected
                .into_iter()
                .map(|symbol| JavaSymbolDefinitionOutput {
                    symbol,
                    identifier_span: span.clone(),
                    declaration_span: span.clone(),
                    confidence: ResolutionConfidence::Resolved,
                }),
        );
    }
    definitions.sort();
    definitions.dedup();
    diagnostics.sort();
    diagnostics.dedup();
    Ok(GeneratedDependencyTypeScan {
        body: DependencyJavaSymbolIndexBody::new(definitions, Vec::new(), diagnostics),
        complete,
    })
}

struct GeneratedJarPin {
    coordinate: Option<String>,
    cache_path: PathBuf,
    hash: ContentHash,
}

// This is a read-only schema adapter, not a lockfile migration or a resolver.
// Preserve v2's pin behavior; newer documents must pass their normal complete
// validation before selecting already-pinned JARs. Generated Gradle projects
// must not inherit the Rust profile or inactive feature-owned dependencies.
fn read_generated_jar_pins(input: &str) -> eyre::Result<Vec<GeneratedJarPin>> {
    let lockfile = parse_document(input)?.into_v4();
    Ok(generated_v3_pins(lockfile.effective_lockfile("gradle")?))
}

fn generated_v3_pins(lockfile: ArtifactLockfileV3) -> Vec<GeneratedJarPin> {
    lockfile
        .artifacts
        .into_iter()
        .map(|artifact| GeneratedJarPin {
            coordinate: artifact.coordinate,
            cache_path: artifact.cache_path,
            hash: artifact.hash,
        })
        .collect()
}

fn class_symbol(qualified_name: &str, kind: JavaSymbolKind) -> JavaSymbolIdentityOutput {
    JavaSymbolIdentityOutput {
        kind,
        owner: qualified_name.to_owned(),
        name: qualified_name
            .rsplit('.')
            .next()
            .unwrap_or(qualified_name)
            .to_owned(),
        descriptor: None,
        qualified_name: qualified_name.to_owned(),
    }
}

fn cached_artifact_path(cache_root: &Path, portable: &Path) -> Option<PathBuf> {
    let relative = portable.strip_prefix(CACHE_PREFIX).ok()?;
    if relative
        .components()
        .any(|component| !matches!(component, Component::Normal(_) | Component::CurDir))
    {
        return None;
    }
    Some(cache_root.join("minecraft-toolchain").join(relative))
}

/// Inspect the cache root, every existing parent, and the JAR itself without
/// following links. A missing component is handled by the ordinary absent-pin
/// diagnostic after this check.
fn cached_path_contains_reparse_point(cache_root: &Path, path: &Path) -> io::Result<bool> {
    for component in path
        .ancestors()
        .take_while(|ancestor| ancestor.starts_with(cache_root))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        match fs::symlink_metadata(component) {
            Ok(metadata) if is_reparse_point(&metadata) => return Ok(true),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error),
        }
    }
    Ok(false)
}

fn is_reparse_point(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn unavailable(coordinate: &str, reason: &str) -> JavaAnalysisDiagnosticOutput {
    JavaAnalysisDiagnosticOutput {
        code: "java.dependency-artifact-unavailable".to_owned(),
        severity: DiagnosticSeverity::Error,
        message: format!("Generated-project dependency `{coordinate}`: {reason}"),
        span: None,
    }
}

fn hash_cached_jar(file: &mut File, algorithm: ContentHashAlgorithm) -> eyre::Result<ContentHash> {
    let mut reader = io::BufReader::new(file);
    let mut buffer = [0_u8; 16 * 1024];
    let mut blake3 = blake3::Hasher::new();
    let mut sha1 = sha1::Sha1::default();
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        match algorithm {
            ContentHashAlgorithm::Blake3 => {
                blake3.update(&buffer[..count]);
            }
            ContentHashAlgorithm::Sha1 => {
                sha1::Digest::update(&mut sha1, &buffer[..count]);
            }
        }
    }
    let mut value = [0_u8; 20];
    match algorithm {
        ContentHashAlgorithm::Blake3 => blake3.finalize_xof().fill(&mut value),
        ContentHashAlgorithm::Sha1 => value.copy_from_slice(&sha1::Digest::finalize(sha1)),
    }
    Ok(ContentHash { value, algorithm })
}

fn class_kind(bytes: &[u8]) -> eyre::Result<JavaSymbolKind> {
    let pool = class_constant_pool(bytes)?;
    let flags = read_u16(bytes, pool.end)?;
    Ok(if flags & 0x2000 != 0 {
        JavaSymbolKind::Annotation
    } else if flags & 0x4000 != 0 {
        JavaSymbolKind::Enum
    } else if flags & 0x0200 != 0 {
        JavaSymbolKind::Interface
    } else {
        JavaSymbolKind::Class
    })
}

struct ClassConstantPool<'a> {
    end: usize,
    utf8: Vec<Option<&'a [u8]>>,
    class_names: Vec<Option<u16>>,
}

fn class_constant_pool(bytes: &[u8]) -> eyre::Result<ClassConstantPool<'_>> {
    eyre::ensure!(
        bytes.get(..4) == Some(&[0xca, 0xfe, 0xba, 0xbe]),
        "invalid classfile magic"
    );
    let pool_count = usize::from(read_u16(bytes, 8)?);
    eyre::ensure!(pool_count > 0, "invalid constant pool count");
    let mut utf8 = vec![None; pool_count];
    let mut class_names = vec![None; pool_count];
    let mut offset = 10;
    let mut index = 1;
    while index < pool_count {
        let tag = *bytes
            .get(offset)
            .ok_or_else(|| eyre::eyre!("truncated constant pool"))?;
        offset += 1;
        let skip = match tag {
            1 => {
                let length = usize::from(read_u16(bytes, offset)?);
                let start = offset + 2;
                let end = start
                    .checked_add(length)
                    .ok_or_else(|| eyre::eyre!("classfile offset overflow"))?;
                utf8[index] = Some(
                    bytes
                        .get(start..end)
                        .ok_or_else(|| eyre::eyre!("truncated constant pool entry"))?,
                );
                2 + length
            }
            3 | 4 | 9 | 10 | 11 | 12 | 17 | 18 => 4,
            5 | 6 => {
                index += 1;
                8
            }
            7 => {
                class_names[index] = Some(read_u16(bytes, offset)?);
                2
            }
            8 | 16 | 19 | 20 => 2,
            15 => 3,
            _ => {
                eyre::bail!("unknown classfile constant tag {tag}");
            }
        };
        offset = offset
            .checked_add(skip)
            .ok_or_else(|| eyre::eyre!("classfile offset overflow"))?;
        eyre::ensure!(offset <= bytes.len(), "truncated constant pool entry");
        index += 1;
    }
    Ok(ClassConstantPool {
        end: offset,
        utf8,
        class_names,
    })
}

fn class_member_symbols(
    bytes: &[u8],
    selector: &JavaSymbolSelector,
) -> eyre::Result<Vec<JavaSymbolIdentityOutput>> {
    let pool = class_constant_pool(bytes)?;
    let mut cursor = pool.end;
    let _access_flags = take_u16(bytes, &mut cursor)?;
    let this_class = usize::from(take_u16(bytes, &mut cursor)?);
    let _super_class = take_u16(bytes, &mut cursor)?;
    let internal_name_index = usize::from(
        pool.class_names
            .get(this_class)
            .copied()
            .flatten()
            .ok_or_else(|| eyre::eyre!("invalid this_class index"))?,
    );
    let expected_internal_name = selector.owner().replace('.', "/");
    eyre::ensure!(
        pool_utf8(&pool, internal_name_index)? == expected_internal_name,
        "classfile owner does not match its JAR entry"
    );
    let interfaces = usize::from(take_u16(bytes, &mut cursor)?);
    advance(bytes, &mut cursor, interfaces * 2)?;
    let mut selected = Vec::new();
    for kind in [JavaSymbolKind::Field, JavaSymbolKind::Method] {
        let count = usize::from(take_u16(bytes, &mut cursor)?);
        for _ in 0..count {
            let _access_flags = take_u16(bytes, &mut cursor)?;
            let name_index = usize::from(take_u16(bytes, &mut cursor)?);
            let descriptor_index = usize::from(take_u16(bytes, &mut cursor)?);
            let attributes = usize::from(take_u16(bytes, &mut cursor)?);
            let name = pool_utf8(&pool, name_index)?;
            let descriptor = pool_utf8(&pool, descriptor_index)?;
            let actual_kind = if kind == JavaSymbolKind::Method && name == "<init>" {
                JavaSymbolKind::Constructor
            } else {
                kind
            };
            let symbol = JavaSymbolIdentityOutput {
                kind: actual_kind,
                owner: selector.owner().to_owned(),
                name: name.to_owned(),
                descriptor: (kind == JavaSymbolKind::Method).then(|| descriptor.to_owned()),
                qualified_name: if kind == JavaSymbolKind::Field {
                    format!("{}.{name}", selector.owner())
                } else {
                    format!("{}.{name}{descriptor}", selector.owner())
                },
            };
            if selector.matches_exact(&symbol) {
                selected.push(symbol);
            }
            skip_attributes(bytes, &mut cursor, attributes)?;
        }
    }
    let class_attributes = usize::from(take_u16(bytes, &mut cursor)?);
    skip_attributes(bytes, &mut cursor, class_attributes)?;
    eyre::ensure!(
        cursor == bytes.len(),
        "trailing or truncated classfile bytes"
    );
    Ok(selected)
}

fn pool_utf8<'a>(pool: &ClassConstantPool<'a>, index: usize) -> eyre::Result<&'a str> {
    let bytes = pool
        .utf8
        .get(index)
        .copied()
        .flatten()
        .ok_or_else(|| eyre::eyre!("invalid constant-pool UTF-8 index"))?;
    Ok(from_utf8(bytes)?)
}

fn skip_attributes(bytes: &[u8], cursor: &mut usize, count: usize) -> eyre::Result<()> {
    for _ in 0..count {
        let _name_index = take_u16(bytes, cursor)?;
        let length = usize::try_from(take_u32(bytes, cursor)?)?;
        advance(bytes, cursor, length)?;
    }
    Ok(())
}

fn advance(bytes: &[u8], cursor: &mut usize, length: usize) -> eyre::Result<()> {
    *cursor = cursor
        .checked_add(length)
        .ok_or_else(|| eyre::eyre!("classfile offset overflow"))?;
    eyre::ensure!(*cursor <= bytes.len(), "truncated classfile");
    Ok(())
}

fn take_u16(bytes: &[u8], cursor: &mut usize) -> eyre::Result<u16> {
    let value = read_u16(bytes, *cursor)?;
    advance(bytes, cursor, 2)?;
    Ok(value)
}

fn take_u32(bytes: &[u8], cursor: &mut usize) -> eyre::Result<u32> {
    let octets: [u8; 4] = bytes
        .get(*cursor..cursor.saturating_add(4))
        .ok_or_else(|| eyre::eyre!("truncated classfile"))?
        .try_into()?;
    advance(bytes, cursor, 4)?;
    Ok(u32::from_be_bytes(octets))
}

fn read_u16(bytes: &[u8], offset: usize) -> eyre::Result<u16> {
    let pair: [u8; 2] = bytes
        .get(offset..offset.saturating_add(2))
        .ok_or_else(|| eyre::eyre!("truncated classfile"))?
        .try_into()?;
    Ok(u16::from_be_bytes(pair))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::CacheHome;
    use crate::toolchain_lockfile_schema::version::v3 as lock_v3;
    use crate::toolchain_lockfile_schema::version::v4 as lock_v4;
    use std::env;
    use std::io::Cursor;
    use std::io::Write as _;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    #[test]
    fn generated_modern_lockfiles_resolve_only_checksum_verified_cached_jars() -> eyre::Result<()> {
        let temporary = tempfile::tempdir()?;
        let project = temporary.path().join("project");
        let cache = temporary.path().join("cache");
        fs::create_dir(&project)?;
        let external = fixture_jar("example/External.class", &minimal_classfile(0x0001));
        let platform = fixture_jar("platform/Platform.class", &minimal_classfile(0x0001));
        let external_hash = ContentHash::from_bytes(&external, ContentHashAlgorithm::Blake3);
        let platform_hash = ContentHash::from_bytes(&platform, ContentHashAlgorithm::Blake3);
        for (name, bytes) in [
            ("library", &external),
            ("minecraft", &platform),
            ("loader", &platform),
        ] {
            let path = cache.join(format!("minecraft-toolchain/maven/fixture/{name}.jar"));
            fs::create_dir_all(path.parent().expect("fixture JAR parent"))?;
            fs::write(path, bytes)?;
        }
        let v3 = modern_fixture(platform_hash, external_hash);
        v3.validate()?;
        let v4 = lock_v4::ArtifactLockfileV4::from_v3(v3.clone());
        let lock = project.join("sfm-toolchain.lock.json");
        fs::write(&lock, facet_json::to_string(&v3)?)?;
        assert!(
            scan_generated_dependency_type(
                &project,
                &cache,
                "example.External",
                &CancellationToken::new(),
            )
            .is_err(),
            "legacy schema-3 lockfiles must be rejected"
        );
        let input = v4.to_canonical_json()?;
        fs::write(&lock, &input)?;
        let scan = scan_generated_dependency_type(
            &project,
            &cache,
            "example.External",
            &CancellationToken::new(),
        )?;
        assert!(scan.complete);
        assert_eq!(scan.body.definitions.len(), 1);
        assert_eq!(scan.body.diagnostics.len(), 0);
        assert_eq!(fs::read_to_string(&lock)?, input);
        let library = cache.join("minecraft-toolchain/maven/fixture/library.jar");
        fs::write(&library, &platform)?;
        let scan = scan_generated_dependency_type(
            &project,
            &cache,
            "example.External",
            &CancellationToken::new(),
        )?;
        assert!(!scan.complete);
        assert_eq!(scan.body.definitions.len(), 0);
        assert!(
            scan.body.diagnostics[0]
                .message
                .contains("checksum does not match")
        );
        Ok(())
    }

    #[test]
    fn generated_v4_lookup_does_not_inherit_disabled_or_rust_profile_components() -> eyre::Result<()>
    {
        let hash = ContentHash::from_bytes(b"fixture", ContentHashAlgorithm::Blake3);
        let mut lock = lock_v4::ArtifactLockfileV4::from_v3(modern_fixture(hash, hash));
        lock.features.push(lock_v4::FeatureV4 {
            id: "optional_library".to_owned(),
            requires: Vec::new(),
            components: vec![lock_v4::FeatureComponentV4 {
                dependency_id: "library".to_owned(),
                component_id: "main".to_owned(),
            }],
            source_sets: Vec::new(),
            source_excludes: Vec::new(),
        });
        lock.profiles
            .iter_mut()
            .find(|profile| profile.id == "rust-toolchain")
            .expect("fixture Rust profile")
            .features
            .push("optional_library".to_owned());
        let input = lock.to_canonical_json()?;
        let pins = read_generated_jar_pins(&input)?;
        assert_eq!(pins.len(), 2);
        assert!(
            pins.iter()
                .all(|pin| !pin.cache_path.ends_with("library.jar"))
        );
        lock.profiles
            .iter_mut()
            .find(|profile| profile.id == "gradle")
            .expect("fixture Gradle profile")
            .features
            .push("optional_library".to_owned());
        assert_eq!(
            read_generated_jar_pins(&lock.to_canonical_json()?)?.len(),
            3
        );
        lock.profiles.retain(|profile| profile.id != "gradle");
        assert!(read_generated_jar_pins(&lock.to_canonical_json()?).is_err());
        Ok(())
    }

    #[test]
    fn generated_modern_lookup_rejects_bad_pins_and_future_schemas_before_cache_reads()
    -> eyre::Result<()> {
        let hash = ContentHash::from_bytes(b"fixture", ContentHashAlgorithm::Blake3);
        let mut lock = lock_v4::ArtifactLockfileV4::from_v3(modern_fixture(hash, hash));
        let input = lock.to_canonical_json()?;
        assert!(
            read_generated_jar_pins(
                &input.replace("\"schema_version\": 4", "\"schema_version\": 99")
            )
            .is_err()
        );
        lock.dependencies[0].components[0]
            .derived_checks
            .expected_hash =
            ContentHash::from_bytes(b"not-the-artifact", ContentHashAlgorithm::Blake3);
        assert!(read_generated_jar_pins(&facet_json::to_string(&lock)?).is_err());
        Ok(())
    }

    fn modern_fixture(
        platform_hash: ContentHash,
        external_hash: ContentHash,
    ) -> lock_v3::ArtifactLockfileV3 {
        let mut dependencies = Vec::new();
        let mut artifacts = Vec::new();
        for (id, kind, hash) in [
            (
                "minecraft",
                lock_v3::DependencyKindV3::Minecraft,
                platform_hash,
            ),
            ("loader", lock_v3::DependencyKindV3::Loader, platform_hash),
            ("library", lock_v3::DependencyKindV3::Library, external_hash),
        ] {
            let coordinate = format!("fixture:{id}:1");
            let cache_path = PathBuf::from(format!("$sfm-cache/maven/fixture/{id}.jar"));
            artifacts.push(lock_v3::ArtifactV3 {
                id: id.to_owned(),
                owner: Some(lock_v3::ArtifactOwnerV3 {
                    dependency_id: id.to_owned(),
                    component_id: "main".to_owned(),
                }),
                purposes: vec![lock_v3::ArtifactPurposeV3::Build],
                coordinate: Some(coordinate.clone()),
                repository_id: Some("fixture".to_owned()),
                url: Some(format!("https://repo.example/{id}.jar")),
                hash,
                cache_path: cache_path.clone(),
                provenance: lock_v3::ArtifactProvenanceV3::RemoteMaven,
                source_git: None,
                source_build: None,
                weak: None,
            });
            dependencies.push(lock_v3::DependencyV3 {
                id: id.to_owned(),
                kind,
                role: if kind == lock_v3::DependencyKindV3::Library {
                    lock_v3::DependencyRoleV3::Library
                } else {
                    lock_v3::DependencyRoleV3::Platform
                },
                display_name: None,
                project_url: None,
                notes: None,
                components: vec![lock_v3::DependencyComponentV3 {
                    id: "main".to_owned(),
                    declaration: lock_v3::ComponentDeclarationV3 {
                        acquisition: lock_v3::ComponentAcquisitionV3::Maven(
                            lock_v3::MavenAcquisitionV3 {
                                requested_coordinate: coordinate.clone(),
                                repository_id: "fixture".to_owned(),
                            },
                        ),
                        scopes: vec![lock_v3::DependencyScopeV3::Compile],
                        bundle: None,
                        artifact_treatment: lock_v3::ArtifactTreatmentV3::Plain,
                        data_run_policy: lock_v3::DataRunPolicyV3::Exclude,
                    },
                    derived_checks: lock_v3::ComponentDerivedChecksV3 {
                        artifact_id: id.to_owned(),
                        resolved_coordinate: Some(coordinate),
                        expected_hash: hash,
                        cache_path,
                    },
                    source_providers: Vec::new(),
                }],
            });
        }
        lock_v3::ArtifactLockfileV3 {
            neoform: None,
            schema_version: 3,
            platform: lock_v3::PlatformV3 {
                minecraft_dependency: "minecraft".to_owned(),
                loader_dependency: "loader".to_owned(),
            },
            policy: lock_v3::LockfilePolicyV3 {
                allow_local_artifact_cache: false,
            },
            repositories: vec![lock_v3::RepositoryV3 {
                id: "fixture".to_owned(),
                url: "https://repo.example/".to_owned(),
            }],
            dependencies,
            artifacts,
        }
    }

    #[test]
    fn generated_1192_cached_type_and_1211_missing_pin_are_isolated() {
        let temporary = tempfile::tempdir().expect("test roots");
        let cache_root = temporary.path().join("cache");
        let cached_jar = cache_root.join("minecraft-toolchain/maven/example/library.jar");
        fs::create_dir_all(cached_jar.parent().expect("JAR parent")).unwrap();
        let jar = fixture_jar("example/External.class", &minimal_classfile(0x0001));
        fs::write(&cached_jar, &jar).unwrap();
        let hash = ContentHash::from_bytes(&jar, ContentHashAlgorithm::Blake3);
        let first = temporary.path().join("mc-version/1.19.2");
        let second = temporary.path().join("mc-version/1.21.1");
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        write_lock(&first, "1.19.2", hash);
        write_lock(&second, "1.21.1", hash);

        let found = scan_generated_dependency_type(
            &first,
            &cache_root,
            "example.External",
            &CancellationToken::new(),
        )
        .unwrap();
        assert!(found.complete);
        assert_eq!(found.body.definitions.len(), 1);
        assert_eq!(
            found.body.definitions[0].symbol.canonical_selector(),
            "example.External"
        );
        assert!(
            found.body.definitions[0]
                .identifier_span
                .path
                .ends_with("External.class")
        );

        fs::remove_file(&cached_jar).unwrap();
        let missing = scan_generated_dependency_type(
            &second,
            &cache_root,
            "example.External",
            &CancellationToken::new(),
        )
        .unwrap();
        assert!(!missing.complete);
        assert_eq!(missing.body.definitions.len(), 0);
        assert_eq!(
            missing.body.diagnostics[0].code,
            "java.dependency-artifact-unavailable"
        );
        assert!(
            missing.body.diagnostics[0]
                .message
                .contains("pinned JAR is absent")
        );

        let changed = fixture_jar("example/External.class", &minimal_classfile(0x0201));
        fs::write(&cached_jar, changed).unwrap();
        let stale = scan_generated_dependency_type(
            &second,
            &cache_root,
            "example.External",
            &CancellationToken::new(),
        )
        .unwrap();
        assert!(!stale.complete);
        assert_eq!(stale.body.definitions.len(), 0);
        assert!(
            stale.body.diagnostics[0]
                .message
                .contains("checksum does not match")
        );

        // A stale JAR without the requested class must not masquerade as a
        // complete lookup that found no matching type.
        let stale_missing_class = fixture_jar("example/Other.class", &minimal_classfile(0x0001));
        fs::write(&cached_jar, &stale_missing_class).unwrap();
        let stale_negative = scan_generated_dependency_type(
            &second,
            &cache_root,
            "example.External",
            &CancellationToken::new(),
        )
        .unwrap();
        assert!(!stale_negative.complete);
        assert_eq!(stale_negative.body.definitions.len(), 0);
        assert!(
            stale_negative.body.diagnostics[0]
                .message
                .contains("checksum does not match")
        );

        write_lock(
            &second,
            "1.21.1",
            ContentHash::from_bytes(&stale_missing_class, ContentHashAlgorithm::Blake3),
        );
        let valid_negative = scan_generated_dependency_type(
            &second,
            &cache_root,
            "example.External",
            &CancellationToken::new(),
        )
        .unwrap();
        assert!(valid_negative.complete);
        assert_eq!(valid_negative.body.definitions.len(), 0);
        assert_eq!(valid_negative.body.diagnostics.len(), 0);
    }

    #[test]
    fn generated_dependency_rejects_linked_jar_and_parent_with_typed_diagnostic() {
        let temporary = tempfile::tempdir().expect("test roots");
        let project_root = temporary.path().join("project");
        fs::create_dir(&project_root).unwrap();
        let outside_dir = temporary.path().join("outside");
        fs::create_dir(&outside_dir).unwrap();
        let outside_jar = outside_dir.join("library.jar");
        let jar = fixture_jar("example/External.class", &minimal_classfile(0x0001));
        fs::write(&outside_jar, &jar).unwrap();
        write_lock(
            &project_root,
            "1.21.1",
            ContentHash::from_bytes(&jar, ContentHashAlgorithm::Blake3),
        );

        let parent_cache = temporary.path().join("parent-cache");
        let parent_link = parent_cache.join("minecraft-toolchain/maven/example");
        fs::create_dir_all(parent_link.parent().unwrap()).unwrap();
        if let Err(error) = symlink_dir(&outside_dir, &parent_link) {
            // Creating symlinks may require a Windows privilege unavailable to
            // the test runner; the production check is platform-independent.
            #[cfg(windows)]
            if error.kind() == io::ErrorKind::PermissionDenied {
                tracing::info!("skipping symlink test: Windows symlink privilege is unavailable");
                return;
            }
            panic!("could not create test directory symlink: {error}");
        }
        assert_linked_pin_unavailable(&project_root, &parent_cache);

        let file_cache = temporary.path().join("file-cache");
        let jar_link = file_cache.join("minecraft-toolchain/maven/example/library.jar");
        fs::create_dir_all(jar_link.parent().unwrap()).unwrap();
        symlink_file(&outside_jar, &jar_link).unwrap();
        assert_linked_pin_unavailable(&project_root, &file_cache);
    }

    #[test]
    #[ignore = "requires the local offline artifact cache"]
    fn real_generated_1192_and_1211_roots_resolve_pinned_types() {
        let minecraft =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../minecraft/projections/sfm-4.34.0");
        let cache = CacheHome(
            env::var_os("SFM_TEST_CACHE_HOME")
                .expect("set SFM_TEST_CACHE_HOME to an offline fixture cache")
                .into(),
        );
        for (version, qualified_name) in [
            ("1.19.2", "org.spongepowered.asm.mixin.Mixin"),
            ("1.21.1", "com.google.gson.Gson"),
        ] {
            let scanned = scan_generated_dependency_type(
                &minecraft.join(format!("mc-{version}")),
                &cache.0,
                qualified_name,
                &CancellationToken::new(),
            )
            .unwrap();
            assert!(
                scanned.complete,
                "{version}: {:?}",
                scanned.body.diagnostics
            );
            assert!(
                scanned
                    .body
                    .definitions
                    .iter()
                    .any(|definition| definition.symbol.qualified_name == qualified_name),
                "{version}: {qualified_name}"
            );
        }
    }

    fn write_lock(root: &Path, version: &str, hash: ContentHash) {
        let input = format!(
            r#"{{"schema_version":4,"platform":{{"minecraft_dependency":"minecraft","loader_dependency":"loader"}},"policy":{{"allow_local_artifact_cache":false}},"repositories":[{{"id":"fixture","url":"https://repo.example/"}}],"features":[],"profiles":[{{"id":"gradle","features":[]}},{{"id":"rust-toolchain","features":[]}}],"dependencies":[{{"id":"minecraft","kind":"minecraft","role":"platform","components":[{{"id":"main","declaration":{{"acquisition":{{"toolchain":{{"kind":"minecraft","requested_version":"{version}"}}}},"scopes":["compile"],"artifact_treatment":"plain","data_run_policy":"include"}},"derived_checks":{{"artifact_id":"mc","expected_hash":"{hash}","cache_path":"$sfm-cache/minecraft/versions/{version}/version.json"}},"source_providers":[]}}]}},{{"id":"loader","kind":"loader","role":"platform","components":[{{"id":"main","declaration":{{"acquisition":{{"toolchain":{{"kind":"loader","requested_version":"1"}}}},"scopes":["compile"],"artifact_treatment":"plain","data_run_policy":"include"}},"derived_checks":{{"artifact_id":"library","resolved_coordinate":"example:library:1","expected_hash":"{hash}","cache_path":"$sfm-cache/maven/example/library.jar"}},"source_providers":[]}}]}}],"artifacts":[{{"id":"mc","owner":{{"dependency_id":"minecraft","component_id":"main"}},"purposes":["build"],"hash":"{hash}","cache_path":"$sfm-cache/minecraft/versions/{version}/version.json","provenance":"remote-http"}},{{"id":"library","owner":{{"dependency_id":"loader","component_id":"main"}},"purposes":["build"],"coordinate":"example:library:1","hash":"{hash}","cache_path":"$sfm-cache/maven/example/library.jar","provenance":"remote-maven"}}]}}"#
        );
        fs::write(root.join("sfm-toolchain.lock.json"), input).unwrap();
    }

    fn assert_linked_pin_unavailable(project_root: &Path, cache_root: &Path) {
        let scanned = scan_generated_dependency_type(
            project_root,
            cache_root,
            "example.External",
            &CancellationToken::new(),
        )
        .unwrap();
        assert!(!scanned.complete);
        assert_eq!(scanned.body.definitions.len(), 0);
        assert_eq!(
            scanned.body.diagnostics[0].code,
            "java.dependency-artifact-unavailable"
        );
        assert!(
            scanned.body.diagnostics[0]
                .message
                .contains("symlink or reparse point")
        );
    }

    #[cfg(windows)]
    fn symlink_dir(target: &Path, link: &Path) -> io::Result<()> {
        use std::os::windows::fs::symlink_dir;
        symlink_dir(target, link)
    }

    #[cfg(not(windows))]
    fn symlink_dir(target: &Path, link: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    #[cfg(windows)]
    fn symlink_file(target: &Path, link: &Path) -> io::Result<()> {
        use std::os::windows::fs::symlink_file;
        symlink_file(target, link)
    }

    #[cfg(not(windows))]
    fn symlink_file(target: &Path, link: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    fn fixture_jar(entry: &str, bytes: &[u8]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .start_file(entry, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(bytes).unwrap();
        writer.finish().unwrap().into_inner()
    }

    fn minimal_classfile(flags: u16) -> Vec<u8> {
        let mut bytes = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 61, 0, 1];
        bytes.extend(flags.to_be_bytes());
        bytes
    }
}
