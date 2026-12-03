pub(crate) fn validate_dimension_resource_location(dimension: &str) -> eyre::Result<()> {
    let Some((namespace, path)) = dimension.split_once(':') else {
        eyre::bail!("packet dimension must be an explicit resource location");
    };
    let valid_namespace = !namespace.is_empty()
        && namespace.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-' | b'.')
        });
    let valid_path = !path.is_empty()
        && !path.contains(':')
        && path.bytes().all(|byte| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || matches!(byte, b'_' | b'-' | b'.' | b'/')
        });
    eyre::ensure!(
        valid_namespace && valid_path,
        "packet dimension is not a valid resource location"
    );
    Ok(())
}
