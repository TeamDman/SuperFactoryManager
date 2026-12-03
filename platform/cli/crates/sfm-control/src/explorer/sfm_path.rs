use super::ExplorerParseError;
use super::SfmPathKind;
use super::component_encoding::decode_component;
use super::component_encoding::encode_component;
use super::parsed_authority_path::ParsedAuthorityPath;
use std::cmp::Ordering;
use std::env::current_dir;
use std::fmt;
use std::fmt::Display;
use std::fmt::Formatter;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

/// One canonical UTF-8 content path.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SfmPath {
    /// Resolver-specific path kind.
    kind: SfmPathKind,
    /// Lowercase resolver scheme.
    scheme: String,
    /// Decoded authority/id component.
    authority: String,
    /// Decoded normalized path segments.
    segments: Vec<String>,
    /// Optional immutable selection revision.
    revision: Option<String>,
    /// Whether the canonical spelling ends in `/`.
    trailing_slash: bool,
}

impl SfmPath {
    /// Parse and validate one canonical resolver path.
    ///
    /// # Errors
    ///
    /// Returns a typed failure for malformed schemes, encoding, or resolver
    /// invariants.
    pub fn parse(text: &str) -> Result<Self, ExplorerParseError> {
        if let Some(offset) = text.find('|') {
            return Err(ExplorerParseError::new(
                "path.pipe-aggregate-forbidden",
                "pipe-concatenated paths are not a path expression",
                offset,
            ));
        }
        if let Some(offset) = text.find(['?', '#']) {
            return Err(ExplorerParseError::new(
                "path.query-fragment-forbidden",
                "content paths do not contain query strings or fragments",
                offset,
            ));
        }
        let (scheme, remainder) = text.split_once("://").ok_or_else(|| {
            ExplorerParseError::new("path.missing-scheme", "expected a resolver path scheme", 0)
        })?;
        if scheme.bytes().any(|byte| byte.is_ascii_uppercase()) {
            return Err(ExplorerParseError::new(
                "path.noncanonical-scheme",
                "path scheme must be lowercase",
                0,
            ));
        }
        if scheme.is_empty() || !valid_scheme(scheme) {
            return Err(ExplorerParseError::new(
                "path.invalid-scheme",
                "unsupported path scheme syntax",
                0,
            ));
        }
        match scheme {
            "file" => Self::parse_file(remainder, scheme.len() + 3),
            "registry" => Self::parse_registry(remainder, scheme.len() + 3),
            "selection" => Self::parse_selection(remainder, scheme.len() + 3),
            _ => Self::parse_contributed(scheme, remainder, scheme.len() + 3),
        }
    }

    /// Convert one native path at the CLI boundary to canonical `file` form.
    ///
    /// # Errors
    ///
    /// Returns a typed failure when the native path is not Unicode, cannot be
    /// made absolute, or traverses above its root.
    pub fn from_native(path: &Path) -> Result<Self, ExplorerParseError> {
        let absolute = if path.is_absolute() {
            path.to_path_buf()
        } else {
            current_dir()
                .map_err(|error| {
                    ExplorerParseError::new(
                        "path.current-directory-unavailable",
                        error.to_string(),
                        0,
                    )
                })?
                .join(path)
        };
        let native = absolute.to_str().ok_or_else(|| {
            ExplorerParseError::new(
                "path.non-utf8-native-path",
                "native path is not valid Unicode",
                0,
            )
        })?;
        let slashed = native.replace('\\', "/");
        if let Some(without_prefix) = slashed.strip_prefix("//") {
            let (host, remainder) = without_prefix.split_once('/').ok_or_else(|| {
                ExplorerParseError::new("path.invalid-unc", "UNC path requires a share", 0)
            })?;
            let segments = normalize_native_segments(remainder, 1)?;
            if segments.is_empty() {
                return Err(ExplorerParseError::new(
                    "path.invalid-unc",
                    "UNC path requires a share",
                    0,
                ));
            }
            return Self::new(
                SfmPathKind::File,
                "file",
                host.to_ascii_lowercase(),
                segments,
                None,
                false,
            );
        }
        let without_root = slashed.trim_start_matches('/');
        let root_floor = usize::from(
            without_root
                .split('/')
                .find(|segment| !segment.is_empty() && *segment != ".")
                .is_some_and(is_drive_segment),
        );
        let mut segments = normalize_native_segments(without_root, root_floor)?;
        if let Some(first) = segments.first_mut()
            && is_drive_segment(first)
        {
            let drive = first.as_bytes()[0].to_ascii_uppercase() as char;
            first.replace_range(0..1, &drive.to_string());
        }
        let drive_root = segments.len() == 1 && is_drive_segment(&segments[0]);
        Self::new(
            SfmPathKind::File,
            "file",
            String::new(),
            segments,
            None,
            drive_root,
        )
    }

    /// Convert a `file` path back into a native path.
    ///
    /// # Errors
    ///
    /// Returns a typed failure for non-file paths.
    pub fn to_native_path(&self) -> Result<PathBuf, ExplorerParseError> {
        if self.kind != SfmPathKind::File {
            return Err(ExplorerParseError::new(
                "path.not-native",
                "only file paths have a native representation",
                0,
            ));
        }
        if !self.authority.is_empty() {
            validate_native_component(&self.authority, false)?;
            let (share, rest) = self.segments.split_first().ok_or_else(|| {
                ExplorerParseError::new(
                    "path.invalid-unc",
                    "UNC file paths require a share component",
                    0,
                )
            })?;
            validate_native_component(share, false)?;
            let root = PathBuf::from(format!(r"\\{}\{}\", self.authority, share));
            return resolve_native_components(&root, rest);
        }
        if self
            .segments
            .first()
            .is_some_and(|value| is_drive_segment(value))
        {
            let root = PathBuf::from(format!(r"{}\", self.segments[0]));
            return resolve_native_components(&root, &self.segments[1..]);
        }
        resolve_native_components(Path::new("/"), &self.segments)
    }

    /// Render the unique canonical text form.
    #[must_use]
    pub fn canonical(&self) -> String {
        if self.kind == SfmPathKind::Selection {
            let revision = self
                .revision
                .as_ref()
                .map_or_default(|value| format!("@{}", encode_component(value)));
            return format!(
                "selection://{}{}",
                encode_component(&self.authority),
                revision
            );
        }
        let mut answer = format!("{}://", self.scheme);
        if !self.authority.is_empty() {
            answer.push_str(&encode_component(&self.authority));
        }
        if self.kind != SfmPathKind::Contributed || !self.segments.is_empty() || self.trailing_slash
        {
            answer.push('/');
        }
        for (index, segment) in self.segments.iter().enumerate() {
            if index > 0 {
                answer.push('/');
            }
            if self.kind == SfmPathKind::File && index == 0 && is_drive_segment(segment) {
                answer.push(segment.as_bytes()[0].to_ascii_uppercase() as char);
                answer.push(':');
            } else {
                answer.push_str(&encode_component(segment));
            }
        }
        if self.trailing_slash && !answer.ends_with('/') {
            answer.push('/');
        }
        answer
    }

    /// Return the final filename extension without a leading dot.
    #[must_use]
    pub fn extension(&self) -> &str {
        let Some(name) = self.segments.last() else {
            return "";
        };
        let Some((stem, extension)) = name.rsplit_once('.') else {
            return "";
        };
        if stem.is_empty() || extension.is_empty() {
            ""
        } else {
            extension
        }
    }

    /// Construct a path from decoded components while enforcing all resolver
    /// invariants and canonical trailing-slash identity rules.
    ///
    /// # Errors
    ///
    /// Returns a typed failure when the kind and scheme disagree or any
    /// resolver-specific invariant is invalid.
    pub fn new(
        kind: SfmPathKind,
        scheme: impl Into<String>,
        authority: impl Into<String>,
        segments: Vec<String>,
        revision: Option<String>,
        trailing_slash: bool,
    ) -> Result<Self, ExplorerParseError> {
        let mut authority = authority.into();
        let mut segments = segments;
        if kind == SfmPathKind::File {
            authority = authority.to_lowercase();
            if let Some(first) = segments.first_mut()
                && is_drive_segment(first)
            {
                let drive = first.as_bytes()[0].to_ascii_uppercase() as char;
                first.replace_range(0..1, &drive.to_string());
            }
        }
        let mut path = Self {
            kind,
            scheme: scheme.into(),
            authority,
            segments,
            revision,
            trailing_slash,
        };
        path.validate()?;
        path.trailing_slash = path.canonical_trailing_slash();
        Ok(path)
    }

    /// Resolver-specific path kind.
    #[must_use]
    pub fn kind(&self) -> SfmPathKind {
        self.kind
    }

    /// Lowercase resolver scheme.
    #[must_use]
    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    /// Decoded authority/id component.
    #[must_use]
    pub fn authority(&self) -> &str {
        &self.authority
    }

    /// Decoded normalized path segments.
    #[must_use]
    pub fn segments(&self) -> &[String] {
        &self.segments
    }

    /// Optional immutable selection revision.
    #[must_use]
    pub fn revision(&self) -> Option<&str> {
        self.revision.as_deref()
    }

    /// Whether the canonical spelling ends in `/`.
    #[must_use]
    pub fn trailing_slash(&self) -> bool {
        self.trailing_slash
    }

    fn parse_file(remainder: &str, source_offset: usize) -> Result<Self, ExplorerParseError> {
        let parsed = ParsedAuthorityPath::parse(remainder, source_offset, true)?;
        let mut segments = parsed.segments;
        if let Some(first) = segments.first_mut()
            && is_drive_segment(first)
        {
            let drive = first.as_bytes()[0].to_ascii_uppercase() as char;
            first.replace_range(0..1, &drive.to_string());
        }
        Self::new(
            SfmPathKind::File,
            "file",
            parsed.authority.to_ascii_lowercase(),
            segments,
            None,
            parsed.trailing_slash,
        )
    }

    fn parse_registry(remainder: &str, source_offset: usize) -> Result<Self, ExplorerParseError> {
        let parsed = ParsedAuthorityPath::parse(remainder, source_offset, false)?;
        if !parsed.authority.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_.-".contains(&byte)
        }) {
            return Err(ExplorerParseError::new(
                "path.invalid-registry-namespace",
                "registry namespace must use ResourceLocation-compatible lowercase characters",
                source_offset,
            ));
        }
        Self::new(
            SfmPathKind::Registry,
            "registry",
            parsed.authority,
            parsed.segments,
            None,
            parsed.trailing_slash,
        )
    }

    fn parse_selection(remainder: &str, source_offset: usize) -> Result<Self, ExplorerParseError> {
        if remainder.is_empty() || remainder.contains('/') {
            return Err(ExplorerParseError::new(
                "path.invalid-selection",
                "selection path requires one encoded id/name",
                source_offset,
            ));
        }
        let mut pieces = remainder.split('@');
        let encoded_name = pieces.next().unwrap_or_default();
        let encoded_revision = pieces.next();
        if pieces.next().is_some() {
            return Err(ExplorerParseError::new(
                "path.invalid-selection-revision",
                "selection path contains more than one revision separator",
                source_offset + encoded_name.len(),
            ));
        }
        if encoded_name.is_empty() || encoded_revision == Some("") {
            return Err(ExplorerParseError::new(
                "path.invalid-selection",
                "selection id/name and revision must not be empty",
                source_offset,
            ));
        }
        let authority = decode_component(encoded_name, source_offset)?;
        let revision = encoded_revision
            .map(|value| decode_component(value, source_offset + encoded_name.len() + 1))
            .transpose()?;
        Self::new(
            SfmPathKind::Selection,
            "selection",
            authority,
            Vec::new(),
            revision,
            false,
        )
    }

    fn parse_contributed(
        scheme: &str,
        remainder: &str,
        source_offset: usize,
    ) -> Result<Self, ExplorerParseError> {
        let parsed = ParsedAuthorityPath::parse(remainder, source_offset, false)?;
        Self::new(
            SfmPathKind::Contributed,
            scheme,
            parsed.authority,
            parsed.segments,
            None,
            parsed.trailing_slash,
        )
    }

    fn canonical_trailing_slash(&self) -> bool {
        match self.kind {
            SfmPathKind::File => {
                self.segments.is_empty()
                    || self.segments.len() == 1
                        && (is_drive_segment(&self.segments[0]) || !self.authority.is_empty())
            }
            SfmPathKind::Registry => self.segments.len() == 1,
            SfmPathKind::Selection => false,
            SfmPathKind::Contributed => self.trailing_slash,
        }
    }

    fn validate(&self) -> Result<(), ExplorerParseError> {
        if !valid_scheme(&self.scheme) {
            return Err(ExplorerParseError::new(
                "path.invalid-scheme",
                "path scheme is not canonical",
                0,
            ));
        }
        let scheme_matches_kind = match self.kind {
            SfmPathKind::File => self.scheme == "file",
            SfmPathKind::Registry => self.scheme == "registry",
            SfmPathKind::Selection => self.scheme == "selection",
            SfmPathKind::Contributed => {
                !matches!(self.scheme.as_str(), "file" | "registry" | "selection")
            }
        };
        if !scheme_matches_kind {
            return Err(ExplorerParseError::new(
                "path.kind-scheme-mismatch",
                "path kind and resolver scheme do not agree",
                0,
            ));
        }
        if self.authority.contains('\0') {
            return Err(ExplorerParseError::new(
                "path.invalid-authority",
                "path authority contains NUL",
                0,
            ));
        }
        if self.segments.iter().any(|segment| {
            segment.is_empty() || segment == "." || segment == ".." || segment.contains('\0')
        }) {
            return Err(ExplorerParseError::new(
                "path.invalid-segment",
                "path segments must be non-empty and normalized",
                0,
            ));
        }
        if self
            .revision
            .as_ref()
            .is_some_and(|value| value.contains('\0'))
        {
            return Err(ExplorerParseError::new(
                "path.invalid-revision",
                "path revision contains NUL",
                0,
            ));
        }
        match self.kind {
            SfmPathKind::File if self.revision.is_some() => Err(ExplorerParseError::new(
                "path.invalid-revision",
                "file paths cannot carry revisions",
                0,
            )),
            SfmPathKind::Registry if self.authority.is_empty() || self.segments.is_empty() => {
                Err(ExplorerParseError::new(
                    "path.invalid-registry",
                    "registry paths require a namespace and registry segment",
                    0,
                ))
            }
            SfmPathKind::Registry
                if !valid_registry_component(&self.authority)
                    || self
                        .segments
                        .iter()
                        .any(|segment| !valid_registry_component(segment)) =>
            {
                Err(ExplorerParseError::new(
                    "path.invalid-registry",
                    "registry paths use ResourceLocation-compatible lowercase segments",
                    0,
                ))
            }
            SfmPathKind::Selection
                if self.authority.is_empty()
                    || !self.segments.is_empty()
                    || self.trailing_slash =>
            {
                Err(ExplorerParseError::new(
                    "path.invalid-selection",
                    "selection paths contain one id/name and an optional revision",
                    0,
                ))
            }
            SfmPathKind::Selection => Ok(()),
            _ if self.revision.is_some() => Err(ExplorerParseError::new(
                "path.invalid-revision",
                "only selection paths may carry a revision",
                0,
            )),
            _ => Ok(()),
        }
    }
}

impl Display for SfmPath {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

impl PartialOrd for SfmPath {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SfmPath {
    fn cmp(&self, other: &Self) -> Ordering {
        self.canonical().cmp(&other.canonical())
    }
}

fn normalize_native_segments(
    path: &str,
    root_floor: usize,
) -> Result<Vec<String>, ExplorerParseError> {
    let mut answer = Vec::new();
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            if answer.len() <= root_floor {
                return Err(ExplorerParseError::new(
                    "path.native-traversal-above-root",
                    "native path traverses above its root",
                    0,
                ));
            }
            answer.pop();
        } else {
            answer.push(segment.to_owned());
        }
    }
    Ok(answer)
}

fn resolve_native_components(
    root: &Path,
    components: &[String],
) -> Result<PathBuf, ExplorerParseError> {
    let mut answer = root.to_path_buf();
    for component in components {
        validate_native_component(component, false)?;
        answer.push(component);
    }
    if !answer.starts_with(root) {
        return Err(ExplorerParseError::new(
            "path.native-component-escape",
            "native path components escape the canonical file root",
            0,
        ));
    }
    Ok(answer)
}

fn validate_native_component(
    component: &str,
    allow_drive_prefix: bool,
) -> Result<(), ExplorerParseError> {
    if component.contains(['/', '\\']) {
        return Err(ExplorerParseError::new(
            "path.native-embedded-separator",
            "a canonical file component decodes to a native path separator",
            0,
        ));
    }
    if !allow_drive_prefix && looks_like_drive_prefix(component) {
        return Err(ExplorerParseError::new(
            "path.native-drive-prefix",
            "a drive prefix is only valid as the first local file component",
            0,
        ));
    }
    let mut components = Path::new(component).components();
    if !matches!(components.next(), Some(Component::Normal(_))) || components.next().is_some() {
        return Err(ExplorerParseError::new(
            "path.native-component-escape",
            "a canonical file component is not one relative native component",
            0,
        ));
    }
    Ok(())
}

fn valid_scheme(scheme: &str) -> bool {
    let mut bytes = scheme.bytes();
    bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
        && bytes.all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'+' | b'.' | b'-')
        })
}

fn valid_registry_component(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_.-".contains(&byte)
        })
}

pub(super) fn is_drive_segment(segment: &str) -> bool {
    let bytes = segment.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn looks_like_drive_prefix(component: &str) -> bool {
    let bytes = component.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

#[cfg(test)]
mod tests {
    use super::super::PathExpression;
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn canonical_concrete_paths_match_java_fixtures() {
        let fixtures = [
            ("file:///c:/tmp", "file:///C:/tmp"),
            ("file://SERVER/share/dir", "file://server/share/dir"),
            ("registry://minecraft/item", "registry://minecraft/item/"),
            (
                "registry://minecraft/item/minecraft/stick",
                "registry://minecraft/item/minecraft/stick",
            ),
            ("selection://my%20selection", "selection://my%20selection"),
            (
                "selection://review@revision-7",
                "selection://review@revision-7",
            ),
            ("example://authority", "example://authority"),
            ("example://authority/", "example://authority/"),
            (
                "example://authority/some%20path",
                "example://authority/some%20path",
            ),
        ];
        for (input, expected) in fixtures {
            let parsed = SfmPath::parse(input).expect("fixture parses");
            assert_eq!(parsed.canonical(), expected);
            assert_eq!(SfmPath::parse(expected).expect("canonical parses"), parsed);
        }
    }

    #[test]
    fn kind_scheme_and_trailing_slash_identity_match_java() {
        assert_eq!(
            SfmPath::parse("file:///C:/tmp").expect("file path"),
            SfmPath::parse("file:///C:/tmp/").expect("file path with slash")
        );
        assert_eq!(
            SfmPath::parse("registry://minecraft/item/").expect("registry root"),
            SfmPath::parse("registry://minecraft/item").expect("registry root without slash")
        );
        assert_ne!(
            SfmPath::parse("example://authority").expect("authority only"),
            SfmPath::parse("example://authority/").expect("authority root")
        );
        assert_ne!(
            SfmPath::parse("example://authority/path").expect("contributed path"),
            SfmPath::parse("example://authority/path/").expect("contributed path with slash")
        );

        let mismatch = SfmPath::new(
            SfmPathKind::File,
            "registry",
            "minecraft",
            vec!["item".to_owned()],
            None,
            true,
        )
        .expect_err("kind and scheme must agree");
        assert_eq!(mismatch.code, "path.kind-scheme-mismatch");

        let selection_slash = SfmPath::new(
            SfmPathKind::Selection,
            "selection",
            "review",
            Vec::new(),
            None,
            true,
        )
        .expect_err("selection paths cannot have a trailing slash");
        assert_eq!(selection_slash.code, "path.invalid-selection");

        let normalized_file = SfmPath::new(
            SfmPathKind::File,
            "file",
            "",
            vec!["c:".to_owned(), "tmp".to_owned()],
            None,
            true,
        )
        .expect("valid decoded file components");
        assert!(!normalized_file.trailing_slash());
        assert_eq!(normalized_file.canonical(), "file:///C:/tmp");
        assert_eq!(normalized_file.kind(), SfmPathKind::File);
        assert_eq!(normalized_file.scheme(), "file");
        assert_eq!(normalized_file.authority(), "");
        assert_eq!(normalized_file.segments(), ["C:", "tmp"]);
        assert_eq!(normalized_file.revision(), None);

        let parsed_file = SfmPath::parse("file:///C:/tmp").expect("canonical file");
        assert_eq!(normalized_file, parsed_file);
        assert_eq!(normalized_file.cmp(&parsed_file), Ordering::Equal);
        let ordered = BTreeSet::from([normalized_file, parsed_file]);
        assert_eq!(ordered.len(), 1);

        let normalized_unc = SfmPath::new(
            SfmPathKind::File,
            "file",
            "SERVER",
            vec!["share".to_owned(), "dir".to_owned()],
            None,
            false,
        )
        .expect("valid decoded UNC components");
        assert_eq!(
            normalized_unc,
            SfmPath::parse("file://server/share/dir").expect("canonical UNC")
        );
    }

    #[test]
    fn native_normalization_preserves_drive_and_unc_share_roots() {
        assert_eq!(
            normalize_native_segments("C:/folder/../file", 1).expect("within drive root"),
            ["C:", "file"]
        );
        assert_eq!(
            normalize_native_segments("share/folder/../file", 1).expect("within UNC share"),
            ["share", "file"]
        );
        assert_eq!(
            normalize_native_segments("C:/../escape", 1)
                .expect_err("drive root cannot be popped")
                .code,
            "path.native-traversal-above-root"
        );
        assert_eq!(
            normalize_native_segments("share/../escape", 1)
                .expect_err("UNC share cannot be popped")
                .code,
            "path.native-traversal-above-root"
        );
    }

    #[cfg(unix)]
    #[test]
    fn malformed_native_os_string_fails_with_typed_non_utf8_diagnostic() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt as _;

        let malformed = OsString::from_vec(vec![b'/', b't', b'm', b'p', b'/', 0xFF]);
        let error = SfmPath::from_native(Path::new(malformed.as_os_str()))
            .expect_err("non-UTF-8 native path must fail closed");

        assert_eq!(error.code, "path.non-utf8-native-path");
    }

    #[cfg(windows)]
    #[test]
    fn native_conversion_cannot_pop_windows_roots() {
        assert_eq!(
            SfmPath::from_native(Path::new(r"C:\..\escape"))
                .expect_err("drive root cannot be popped")
                .code,
            "path.native-traversal-above-root"
        );
        assert_eq!(
            SfmPath::from_native(Path::new(r"\\server\share\..\escape"))
                .expect_err("UNC share cannot be popped")
                .code,
            "path.native-traversal-above-root"
        );
    }

    #[test]
    fn native_conversion_rejects_decoded_separators_and_root_changing_components() {
        for canonical in [
            "file:///C:/safe/..%5Cescape",
            "file:///C:/safe/part%2Fescape",
            "file://server%5Cescape/share",
        ] {
            assert_eq!(
                SfmPath::parse(canonical)
                    .expect("canonical path parses")
                    .to_native_path()
                    .expect_err("native boundary rejects embedded separator")
                    .code,
                "path.native-embedded-separator"
            );
        }
        assert_eq!(
            SfmPath::parse("file:///C:/safe/D%3A/escape")
                .expect("canonical path parses")
                .to_native_path()
                .expect_err("nested drive prefix is rejected")
                .code,
            "path.native-drive-prefix"
        );
    }

    #[cfg(windows)]
    #[test]
    fn native_unicode_paths_round_trip_like_java() {
        let root = tempfile::tempdir().expect("temporary directory");
        let native = root.path().join("folder with spaces").join("π.txt");
        let path = SfmPath::from_native(&native).expect("native path converts");
        assert_eq!(path.kind(), SfmPathKind::File);
        assert!(path.canonical().starts_with("file:///"));
        assert!(path.canonical().contains("folder%20with%20spaces"));
        assert!(path.canonical().contains("%CF%80.txt"));
        assert_eq!(
            path.to_native_path().expect("native representation"),
            native
        );
        assert_eq!(
            SfmPath::parse(&path.canonical()).expect("canonical round trip"),
            path
        );
    }

    #[test]
    fn malformed_encoding_dot_segments_and_pipe_fail_closed() {
        assert_eq!(
            SfmPath::parse("file:///C:/bad%2")
                .expect_err("invalid percent")
                .code,
            "text.invalid-percent-escape"
        );
        assert_eq!(
            SfmPath::parse("file:///C:/a/../b")
                .expect_err("dot segment")
                .code,
            "path.noncanonical-segment"
        );
        assert_eq!(
            PathExpression::parse("file:///C:/a|file:///C:/b")
                .expect_err("pipe")
                .code,
            "path-expression.pipe-aggregate-forbidden"
        );
        assert_eq!(
            SfmPath::parse("file:///C:/%FF")
                .expect_err("invalid UTF-8")
                .code,
            "text.invalid-utf8"
        );
        assert_eq!(
            SfmPath::parse("File:///C:/tmp")
                .expect_err("uppercase scheme")
                .code,
            "path.noncanonical-scheme"
        );
    }
}
