//! Persistent stat-keyed file hash cache for non-refresh development builds.
//!
//! Never used for release builds, `--refresh` invocations, or verification audits.
//! Entries are keyed by `(normalized_path, algorithm)` and validated against
//! `(file_len, mtime_secs, mtime_nanos)`. On load, entries modified within the
//! racy timestamp window of the cache's write timestamp are discarded so rapid
//! same-tick writes cannot poison later invocations.

use eyre::Context as _;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::collections::HashMap;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::RwLock;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;
use tempfile::NamedTempFile;

const CACHE_MAGIC: &[u8; 8] = b"SFMSTAT1";
const CACHE_FILENAME: &str = "dev-stat-blake3-v1.bin";
const MAX_ENTRIES: usize = 100_000;
const RACY_WINDOW: Duration = Duration::from_millis(50);

type StatCacheKey = (String, u8);
type StatCacheRecord = (u64, u64, u32, [u8; 20]);

static PROCESS_CACHES: OnceLock<Mutex<HashMap<PathBuf, Arc<DevStatHashCache>>>> = OnceLock::new();

#[derive(Debug)]
pub(crate) struct DevStatHashCache {
    file_path: PathBuf,
    entries: RwLock<HashMap<StatCacheKey, StatCacheRecord>>,
    dirty: AtomicBool,
}

impl DevStatHashCache {
    pub(crate) fn for_common_cache_dir(common_cache_dir: &Path) -> Arc<Self> {
        let key = dunce::simplified(common_cache_dir).to_path_buf();
        let registry = PROCESS_CACHES.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut map) = registry.lock() {
            return Arc::clone(map.entry(key.clone()).or_insert_with(|| {
                let file_path = key.join("state").join(CACHE_FILENAME);
                Arc::new(Self::open_at(file_path))
            }));
        }
        Arc::new(Self::open_at(key.join("state").join(CACHE_FILENAME)))
    }

    pub(crate) fn invalidate_prefix_global(prefix: &Path) {
        let Some(registry) = PROCESS_CACHES.get() else {
            return;
        };
        let caches: Vec<Arc<Self>> = registry
            .lock()
            .map_or_default(|map| map.values().cloned().collect());
        for cache in caches {
            cache.invalidate_prefix(prefix);
        }
    }

    fn open_at(file_path: PathBuf) -> Self {
        let entries = load_entries(&file_path);
        Self {
            file_path,
            entries: RwLock::new(entries),
            dirty: AtomicBool::new(false),
        }
    }

    pub(crate) fn hash_file(
        &self,
        path: &Path,
        algorithm: ContentHashAlgorithm,
    ) -> eyre::Result<ContentHash> {
        let Some((key, len, mtime_secs, mtime_nanos)) = stat_key(path, algorithm)? else {
            return ContentHash::from_path(path, algorithm);
        };

        if let Ok(guard) = self.entries.read()
            && let Some(&(cached_len, cached_secs, cached_nanos, digest)) = guard.get(&key)
            && cached_len == len
            && cached_secs == mtime_secs
            && cached_nanos == mtime_nanos
        {
            return Ok(ContentHash {
                value: digest,
                algorithm,
            });
        }

        let hash = ContentHash::from_path(path, algorithm)?;
        if let Ok(mut guard) = self.entries.write() {
            if guard.len() >= MAX_ENTRIES && !guard.contains_key(&key) {
                guard.clear();
            }
            guard.insert(key, (len, mtime_secs, mtime_nanos, hash.value));
            self.dirty.store(true, Ordering::Release);
        }
        Ok(hash)
    }

    pub(crate) fn invalidate_prefix(&self, prefix: &Path) {
        let Some(normalized) = normalize_path_key(prefix) else {
            return;
        };
        let canonical = fs::canonicalize(prefix)
            .ok()
            .and_then(|path| normalize_path_key(&path));
        if let Ok(mut guard) = self.entries.write() {
            let before = guard.len();
            guard.retain(|(entry_path, _), _| {
                !path_matches_prefix(entry_path, &normalized)
                    && canonical
                        .as_deref()
                        .is_none_or(|canon| !path_matches_prefix(entry_path, canon))
            });
            if guard.len() != before {
                self.dirty.store(true, Ordering::Release);
            }
        }
    }

    pub(crate) fn flush(&self) {
        if !self.dirty.swap(false, Ordering::AcqRel) {
            return;
        }
        let snapshot: Vec<(StatCacheKey, StatCacheRecord)> = match self.entries.read() {
            Ok(guard) => guard
                .iter()
                .map(|((path, algo), &record)| ((path.clone(), *algo), record))
                .collect(),
            Err(_) => return,
        };
        if let Err(error) = write_entries(&self.file_path, &snapshot, SystemTime::now()) {
            tracing::debug!(
                path = %self.file_path.display(),
                %error,
                "Skipped persisting dev stat hash cache"
            );
        }
    }
}

fn path_matches_prefix(entry_path: &str, prefix: &str) -> bool {
    let trimmed_prefix = prefix.trim_end_matches('/');
    entry_path == trimmed_prefix
        || entry_path
            .strip_prefix(trimmed_prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn normalize_path_key(path: &Path) -> Option<String> {
    let simplified = dunce::simplified(path);
    let text = simplified.to_str()?;
    Some(text.replace('\\', "/"))
}

const fn algorithm_tag(algorithm: ContentHashAlgorithm) -> u8 {
    match algorithm {
        ContentHashAlgorithm::Sha1 => 0,
        ContentHashAlgorithm::Blake3 => 1,
    }
}

fn stat_key(
    path: &Path,
    algorithm: ContentHashAlgorithm,
) -> eyre::Result<Option<(StatCacheKey, u64, u64, u32)>> {
    let metadata =
        fs::metadata(path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    if !metadata.is_file() {
        return Ok(None);
    }
    let Some(normalized) = normalize_path_key(path) else {
        return Ok(None);
    };
    let Ok(modified) = metadata.modified() else {
        return Ok(None);
    };
    let Ok(since_epoch) = modified.duration_since(UNIX_EPOCH) else {
        return Ok(None);
    };
    Ok(Some((
        (normalized, algorithm_tag(algorithm)),
        metadata.len(),
        since_epoch.as_secs(),
        since_epoch.subsec_nanos(),
    )))
}

fn load_entries(path: &Path) -> HashMap<StatCacheKey, StatCacheRecord> {
    let Ok(bytes) = fs::read(path) else {
        return HashMap::new();
    };
    parse_entries(&bytes).unwrap_or_default()
}

fn parse_entries(bytes: &[u8]) -> Option<HashMap<StatCacheKey, StatCacheRecord>> {
    if bytes.len() < 24 || &bytes[..8] != CACHE_MAGIC {
        return None;
    }
    let saved_secs = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
    let saved_nanos = u32::from_le_bytes(bytes[16..20].try_into().ok()?);
    let count = usize::try_from(u32::from_le_bytes(bytes[20..24].try_into().ok()?)).ok()?;
    if count > MAX_ENTRIES {
        return None;
    }
    let saved_at = Duration::new(saved_secs, saved_nanos);
    let racy_cutoff = saved_at.saturating_sub(RACY_WINDOW);

    let mut cursor = 24_usize;
    let mut map = HashMap::with_capacity(count);
    for _ in 0..count {
        let path_len = usize::try_from(read_u32(bytes, &mut cursor)?).ok()?;
        let path_bytes = read_slice(bytes, &mut cursor, path_len)?;
        let path_str = from_utf8(path_bytes).ok()?.to_owned();
        let algo = *read_slice(bytes, &mut cursor, 1)?.first()?;
        if algo > 1 {
            return None;
        }
        let len = read_u64(bytes, &mut cursor)?;
        let mtime_secs = read_u64(bytes, &mut cursor)?;
        let mtime_nanos = read_u32(bytes, &mut cursor)?;
        let digest_slice = read_slice(bytes, &mut cursor, 20)?;
        let mut digest = [0_u8; 20];
        digest.copy_from_slice(digest_slice);
        let entry_mtime = Duration::new(mtime_secs, mtime_nanos);
        if entry_mtime < racy_cutoff {
            map.insert((path_str, algo), (len, mtime_secs, mtime_nanos, digest));
        }
    }
    if cursor != bytes.len() {
        return None;
    }
    Some(map)
}

fn read_slice<'a>(bytes: &'a [u8], cursor: &mut usize, len: usize) -> Option<&'a [u8]> {
    let end = cursor.checked_add(len)?;
    let slice = bytes.get(*cursor..end)?;
    *cursor = end;
    Some(slice)
}

fn read_u32(bytes: &[u8], cursor: &mut usize) -> Option<u32> {
    let slice = read_slice(bytes, cursor, 4)?;
    Some(u32::from_le_bytes(slice.try_into().ok()?))
}

fn read_u64(bytes: &[u8], cursor: &mut usize) -> Option<u64> {
    let slice = read_slice(bytes, cursor, 8)?;
    Some(u64::from_le_bytes(slice.try_into().ok()?))
}

fn write_entries(
    path: &Path,
    entries: &[(StatCacheKey, StatCacheRecord)],
    saved_at: SystemTime,
) -> eyre::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("Stat cache path has no parent: {}", path.display()))?;
    fs::create_dir_all(parent)?;
    let saved_duration = saved_at.duration_since(UNIX_EPOCH).unwrap_or_default();
    let count = u32::try_from(entries.len().min(MAX_ENTRIES))
        .wrap_err("Dev stat cache entry count overflow")?;

    let mut buffer = Vec::with_capacity(24 + entries.len() * 128);
    buffer.extend_from_slice(CACHE_MAGIC);
    buffer.extend_from_slice(&saved_duration.as_secs().to_le_bytes());
    buffer.extend_from_slice(&saved_duration.subsec_nanos().to_le_bytes());
    buffer.extend_from_slice(&count.to_le_bytes());
    for ((entry_path, algo), (len, mtime_secs, mtime_nanos, digest)) in
        entries.iter().take(MAX_ENTRIES)
    {
        let path_bytes = entry_path.as_bytes();
        let path_len =
            u32::try_from(path_bytes.len()).wrap_err("Dev stat cache path length overflow")?;
        buffer.extend_from_slice(&path_len.to_le_bytes());
        buffer.extend_from_slice(path_bytes);
        buffer.push(*algo);
        buffer.extend_from_slice(&len.to_le_bytes());
        buffer.extend_from_slice(&mtime_secs.to_le_bytes());
        buffer.extend_from_slice(&mtime_nanos.to_le_bytes());
        buffer.extend_from_slice(digest);
    }

    let mut temp = NamedTempFile::new_in(parent)?;
    temp.write_all(&buffer)?;
    temp.flush()?;
    temp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn hashes_files_persists_and_invalidates_on_length_or_prefix() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        let cache_file = dir.path().join("state").join(CACHE_FILENAME);
        let sample_dir = dir.path().join("classes");
        fs::create_dir_all(&sample_dir)?;
        let sample = sample_dir.join("Example.class");
        fs::write(&sample, b"hello world")?;

        // Wait past the 50 ms racy timestamp cutoff before persisting.
        thread::sleep(Duration::from_millis(80));

        let cache = DevStatHashCache::open_at(cache_file.clone());
        let expected_b3 = ContentHash::from_bytes(b"hello world", ContentHashAlgorithm::Blake3);
        let expected_sha1 = ContentHash::from_bytes(b"hello world", ContentHashAlgorithm::Sha1);
        assert_eq!(
            cache.hash_file(&sample, ContentHashAlgorithm::Blake3)?,
            expected_b3
        );
        assert_eq!(
            cache.hash_file(&sample, ContentHashAlgorithm::Sha1)?,
            expected_sha1
        );
        cache.flush();
        assert!(cache_file.is_file());

        let reloaded = DevStatHashCache::open_at(cache_file.clone());
        assert_eq!(reloaded.entries.read().unwrap().len(), 2);
        assert_eq!(
            reloaded.hash_file(&sample, ContentHashAlgorithm::Blake3)?,
            expected_b3
        );

        // Changing byte length invalidates automatically without manual prefix drop.
        fs::write(&sample, b"hello world!!")?;
        let updated = ContentHash::from_bytes(b"hello world!!", ContentHashAlgorithm::Blake3);
        assert_eq!(
            reloaded.hash_file(&sample, ContentHashAlgorithm::Blake3)?,
            updated
        );

        // Explicit prefix invalidation clears entries under that directory.
        reloaded.invalidate_prefix(&sample_dir);
        assert!(reloaded.entries.read().unwrap().is_empty());
        Ok(())
    }

    #[test]
    fn discards_racy_entries_and_recovers_from_corrupt_files() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        let cache_file = dir.path().join("state").join(CACHE_FILENAME);
        fs::create_dir_all(cache_file.parent().unwrap())?;
        fs::write(&cache_file, b"not-a-valid-cache")?;
        let recovered = DevStatHashCache::open_at(cache_file.clone());
        assert!(recovered.entries.read().unwrap().is_empty());

        let now = SystemTime::now();
        let now_dur = now.duration_since(UNIX_EPOCH)?;
        let old_dur = now_dur.saturating_sub(Duration::from_secs(5));
        let entries = vec![
            (
                ("D:/old.class".to_owned(), 1_u8),
                (
                    10_u64,
                    old_dur.as_secs(),
                    old_dur.subsec_nanos(),
                    [1_u8; 20],
                ),
            ),
            (
                ("D:/racy.class".to_owned(), 1_u8),
                (
                    10_u64,
                    now_dur.as_secs(),
                    now_dur.subsec_nanos(),
                    [2_u8; 20],
                ),
            ),
        ];
        write_entries(&cache_file, &entries, now)?;
        let reloaded = DevStatHashCache::open_at(cache_file);
        let guard = reloaded.entries.read().unwrap();
        assert_eq!(guard.len(), 1);
        assert!(guard.contains_key(&("D:/old.class".to_owned(), 1_u8)));
        assert!(!guard.contains_key(&("D:/racy.class".to_owned(), 1_u8)));
        Ok(())
    }
}
