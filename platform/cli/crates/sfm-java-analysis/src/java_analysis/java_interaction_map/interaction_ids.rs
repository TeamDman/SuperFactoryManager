use blake3::Hasher;

pub(super) fn stable_id(prefix: &str, parts: &[&str]) -> String {
    let mut hasher = Hasher::new();
    for part in parts {
        hasher.update(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    let hash = hasher.finalize();
    format!("{prefix}:{}", &hash.to_hex()[..24])
}

pub(super) fn short_fingerprint(fingerprint: &str) -> String {
    fingerprint
        .strip_prefix("blake3:")
        .or_else(|| fingerprint.strip_prefix("sha256:"))
        .unwrap_or(fingerprint)
        .chars()
        .take(16)
        .collect()
}
