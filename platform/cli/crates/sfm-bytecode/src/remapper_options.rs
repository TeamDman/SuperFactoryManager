use std::collections::BTreeMap;

/// Configuration flags for [`crate::BytecodeRemapper`] covering `SpecialSource`, `FART`,
/// and `fg.deobf` SRG constant-string rewriting in a single pass.
#[derive(Debug, Default, Clone)]
pub struct RemapperOptions {
    /// Updates `SourceFile` attribute to match the mapped outer class basename (`--src-fix`).
    pub fix_source_file: bool,
    /// Reconstructs missing `Record` components and enforces private non-static final record fields (`--record-fix`).
    pub fix_records: bool,
    /// Strips JAR signature files (`META-INF/*.SF`, `*.RSA`, `*.DSA`, `*.EC`) during archive remap.
    pub strip_signatures: bool,
    /// Optional unique SRG member-name rewrite table (`f_12345_ -> foo`, `m_67890_ -> bar`)
    /// applied to all remaining matching `CONSTANT_Utf8` entries in the same pass (covering
    /// `CONSTANT_String`, annotation strings, and Mixin `@Shadow`/`@Accessor`/`@Invoker` names).
    pub srg_member_constants: Option<BTreeMap<String, String>>,
}
