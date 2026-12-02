use blake3::Hasher;

pub(super) fn hash_part(hasher: &mut Hasher, part: &str) {
    hasher.update(&(part.len() as u64).to_le_bytes());
    hasher.update(part.as_bytes());
}

pub(super) fn hash_sorted_strings(hasher: &mut Hasher, domain: &str, parts: &[String]) {
    let mut sorted = parts.iter().collect::<Vec<_>>();
    sorted.sort();
    hash_part(hasher, domain);
    hash_part(hasher, &sorted.len().to_string());
    for part in sorted {
        hash_part(hasher, part);
    }
}
