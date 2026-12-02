use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct ProjectionTarget {
    /// Stable matrix ID, such as `1.21.0`; it need not equal the Gradle value.
    pub id: String,
    /// Template `targets` map key, such as `mc_1_21_0`. It is intentionally
    /// distinct from the dotted matrix ID, which cannot appear in a directive.
    pub template_key: String,
    /// Exact Gradle Minecraft version, such as `1.21` for the `1.21.0` target.
    pub minecraft_version: String,
    pub loader: String,
    pub java_major: u16,
    /// Repository-relative output project path for the checked-in preset.
    pub project_dir: String,
}
