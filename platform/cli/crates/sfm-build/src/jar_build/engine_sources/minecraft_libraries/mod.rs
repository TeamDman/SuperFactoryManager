mod minecraft_library_jar;
mod resolve;

#[cfg(test)]
pub(in crate::jar_build::engine) use minecraft_library_jar::minecraft_library_jars_from_version_json;
pub(in crate::jar_build::engine) use resolve::resolve_current_minecraft_libraries;
pub(in crate::jar_build::engine) use resolve::write_minecraft_libraries_cfg;
