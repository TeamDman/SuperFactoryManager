use crate::jar_build::SourceCatalogCategory;
use std::path::PathBuf;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(in crate::jar_build::engine) struct StaticJavaCatalogEntry {
    pub(in crate::jar_build::engine) category: SourceCatalogCategory,
    pub(in crate::jar_build::engine) id: String,
    pub(in crate::jar_build::engine) class_name: String,
    pub(in crate::jar_build::engine) method_name: Option<String>,
    pub(in crate::jar_build::engine) source_path: PathBuf,
    pub(in crate::jar_build::engine) source_line: usize,
    pub(in crate::jar_build::engine) dynamic: bool,
}

pub(in crate::jar_build::engine) fn format_static_catalog_entry(
    entry: &StaticJavaCatalogEntry,
) -> String {
    let dynamic = if entry.dynamic { " dynamic" } else { "" };
    let method = entry
        .method_name
        .as_deref()
        .map_or_else(String::new, |name| format!("#{name}"));
    format!(
        "{}{}  {}{}  {}:{}",
        entry.id,
        dynamic,
        entry.class_name,
        method,
        entry.source_path.display(),
        entry.source_line
    )
}
