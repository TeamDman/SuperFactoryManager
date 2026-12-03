use crate::jar_build::json_path::JsonOptionalPath;
use crate::jar_build::json_path::JsonPath;
use facet::Facet;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub(crate) struct JavaPlan {
    // todo(2026-06-17) this can probably be removed in favour of jdk.rs#ResolvedJava
    #[facet(proxy = JsonPath)]
    pub(crate) executable: PathBuf,
    #[facet(proxy = JsonOptionalPath)]
    pub(crate) home: Option<PathBuf>,
    pub(crate) version_output: String,
    pub(crate) major_version: u32,
    pub(crate) selection: String,
    pub(crate) pin_url: Option<String>,
    pub(crate) pin_sha512: Option<String>,
    #[facet(default, skip_unless_truthy)]
    pub(crate) pin_spec_identity: Option<String>,
    #[facet(skip_serializing)]
    pub(crate) execution_identity: Option<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(crate) java_trust_sha256: Option<String>,
}

impl JavaPlan {
    /// Include the authenticated SDK bytes in Java-dependent cache keys. A
    /// different JBRSDK archive can report the same `java -version` string.
    pub(crate) fn cache_identity(&self) -> String {
        let identity = if let Some(identity) = &self.execution_identity {
            identity.clone()
        } else {
            match self.pin_sha512.as_deref() {
                Some(digest) => format!("{}\nlockfile-jbrsdk-sha512={digest}", self.version_output),
                None if self.selection == "explicit-java-home" => {
                    format!(
                        "{}\nexplicit-java-home={:?}",
                        self.version_output, self.home
                    )
                }
                None => self.version_output.clone(),
            }
        };
        self.java_trust_sha256.as_ref().map_or_else(
            || identity.clone(),
            |digest| format!("{identity}\njava-trust-store={digest}"),
        )
    }
}
