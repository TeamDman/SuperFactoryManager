use eyre::Result;
use eyre::ensure;
use facet::Facet;
use reqwest::Url;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct NeoformToolchain {
    pub compiler_release: u16,
    pub minimum_tool_jvm: u16,
    pub parents: Vec<NeoformParent>,
    pub tools: Vec<String>,
    pub libraries: Vec<String>,
    pub function_classpaths: Vec<NeoformFunction>,
    pub artifacts: Vec<NeoformArtifact>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct NeoformParent {
    pub coordinate: String,
    pub original_content_hash: String,
    pub bytes: usize,
    pub sha256: String,
    pub entry: String,
    pub entry_sha256: String,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct NeoformFunction {
    pub node: String,
    pub coordinates: Vec<String>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct NeoformArtifact {
    pub coordinate: String,
    pub url: String,
    pub bytes: usize,
    pub sha256: String,
}

impl NeoformArtifact {
    ///
    /// # Errors
    /// Returns an error if the toolchain declaration violates the schema.
    pub fn maven_path(&self) -> Result<PathBuf> {
        let parts: Vec<_> = self.coordinate.split(':').collect();
        let [group, artifact, version, classifier @ ..] = parts.as_slice() else {
            eyre::bail!("invalid NeoForm Maven coordinate: {}", self.coordinate);
        };
        ensure!(
            classifier.len() <= 1
                && group
                    .split('.')
                    .all(|p| !p.is_empty()
                        && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
                && parts[1..].iter().all(|p| !p.is_empty()
                    && !matches!(*p, "." | "..")
                    && p.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))),
            "invalid NeoForm Maven coordinate: {}",
            self.coordinate
        );
        let classifier = classifier
            .first()
            .map_or(String::new(), |part| format!("-{part}"));
        let name = format!("{artifact}-{version}{classifier}.jar");
        Ok(Path::new(&group.replace('.', "/"))
            .join(artifact)
            .join(version)
            .join(name))
    }

    fn validate(&self) -> Result<()> {
        let url = Url::parse(&self.url)?;
        let path = self.maven_path()?.to_string_lossy().replace('\\', "/");
        ensure!(
            url.scheme() == "https"
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
                && url.path().ends_with(&format!("/{path}")),
            "NeoForm URL does not identify its locked Maven coordinate: {}",
            self.coordinate
        );
        ensure!(
            self.bytes > 0 && self.bytes <= 64 * 1024 * 1024 && valid_sha256(&self.sha256),
            "invalid NeoForm artifact size or SHA-256: {}",
            self.coordinate
        );
        Ok(())
    }
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

impl NeoformToolchain {
    ///
    /// # Errors
    /// Returns an error if the pinned `NeoForm` toolchain is inconsistent.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.compiler_release > 0 && self.minimum_tool_jvm >= self.compiler_release,
            "invalid NeoForm Java versions"
        );
        let mut parents = BTreeSet::new();
        for parent in &self.parents {
            ensure!(
                parents.insert(&parent.coordinate)
                    && parent.bytes > 0
                    && parent.bytes <= 128 * 1024 * 1024
                    && valid_sha256(&parent.sha256)
                    && valid_sha256(&parent.entry_sha256)
                    && !parent.entry.is_empty(),
                "invalid or duplicate NeoForm parent: {}",
                parent.coordinate
            );
        }
        ensure!(
            !parents.is_empty() && !self.tools.is_empty() && !self.function_classpaths.is_empty(),
            "missing NeoForm parents, tools, or functions"
        );
        let mut pins = BTreeSet::new();
        let mut urls = BTreeSet::new();
        for artifact in &self.artifacts {
            artifact.validate()?;
            ensure!(
                pins.insert(&artifact.coordinate) && urls.insert(&artifact.url),
                "duplicate NeoForm coordinate or URL: {}",
                artifact.coordinate
            );
        }
        let tools = self.tools.iter().collect::<BTreeSet<_>>();
        let selected = self
            .tools
            .iter()
            .chain(&self.libraries)
            .collect::<BTreeSet<_>>();
        ensure!(
            selected.len() == self.tools.len() + self.libraries.len() && pins == selected,
            "NeoForm tools and libraries must reference each locked artifact exactly once"
        );
        let mut nodes = BTreeSet::new();
        for function in &self.function_classpaths {
            ensure!(
                !function.node.is_empty()
                    && nodes.insert(&function.node)
                    && !function.coordinates.is_empty()
                    && function
                        .coordinates
                        .iter()
                        .all(|coordinate| tools.contains(coordinate)),
                "invalid NeoForm function classpath: {}",
                function.node
            );
        }
        Ok(())
    }
}
