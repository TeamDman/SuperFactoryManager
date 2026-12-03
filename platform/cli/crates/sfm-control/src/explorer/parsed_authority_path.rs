use super::ExplorerParseError;
use super::component_encoding::decode_component;
use super::sfm_path::is_drive_segment;

#[derive(Debug)]
pub(super) struct ParsedAuthorityPath {
    pub(super) authority: String,
    pub(super) segments: Vec<String>,
    pub(super) trailing_slash: bool,
}

impl ParsedAuthorityPath {
    pub(super) fn parse(
        remainder: &str,
        source_offset: usize,
        allow_empty_authority: bool,
    ) -> Result<Self, ExplorerParseError> {
        let (encoded_authority, mut encoded_path) = remainder
            .split_once('/')
            .map_or((remainder, ""), |(authority, path)| (authority, path));
        if !allow_empty_authority && encoded_authority.is_empty() {
            return Err(ExplorerParseError::new(
                "path.missing-authority",
                "path authority is required",
                source_offset,
            ));
        }
        let authority = decode_component(encoded_authority, source_offset)?;
        let had_slash = remainder.contains('/');
        let trailing_slash = (!encoded_path.is_empty() && encoded_path.ends_with('/'))
            || (encoded_path.is_empty() && had_slash);
        if trailing_slash && !encoded_path.is_empty() {
            encoded_path = &encoded_path[..encoded_path.len() - 1];
        }
        if let Some(relative_offset) = encoded_path.find("//") {
            return Err(ExplorerParseError::new(
                "path.empty-segment",
                "canonical paths do not contain empty segments",
                source_offset + encoded_authority.len() + 1 + relative_offset,
            ));
        }
        let mut segments = Vec::new();
        if !encoded_path.is_empty() {
            let mut segment_offset = source_offset + encoded_authority.len() + 1;
            for encoded_segment in encoded_path.split('/') {
                let segment = if segments.is_empty()
                    && allow_empty_authority
                    && is_drive_segment(encoded_segment)
                {
                    format!(
                        "{}:",
                        encoded_segment.as_bytes()[0].to_ascii_uppercase() as char
                    )
                } else {
                    decode_component(encoded_segment, segment_offset)?
                };
                if segment == "." || segment == ".." {
                    return Err(ExplorerParseError::new(
                        "path.noncanonical-segment",
                        "canonical paths must normalize dot segments",
                        segment_offset,
                    ));
                }
                segments.push(segment);
                segment_offset += encoded_segment.len() + 1;
            }
        }
        Ok(Self {
            authority,
            segments,
            trailing_slash,
        })
    }
}
