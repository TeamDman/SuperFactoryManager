mod compare_jars;
mod compare_reports;
mod normalize_jar;
pub(in crate::jar_build::engine) use compare_jars::compare_jars;
#[cfg(test)]
pub(in crate::jar_build::engine) use compare_jars::resolve_compare_paths;
pub(in crate::jar_build::engine) use compare_jars::resolve_compare_paths_in_minecraft_dir;
pub(in crate::jar_build::engine) use compare_reports::emit_compare_report;
pub(in crate::jar_build::engine) use compare_reports::write_compare_reports;
#[cfg(test)]
pub(in crate::jar_build::engine) use normalize_jar::normalize_manifest_bytes;
