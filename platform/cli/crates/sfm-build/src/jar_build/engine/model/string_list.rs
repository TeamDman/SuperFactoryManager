use facet::Facet;

#[derive(Debug, Facet)]
#[facet(untagged)]
#[repr(u8)]
pub(crate) enum StringList {
    One(String),
    Many(Vec<String>),
}

impl StringList {
    pub(crate) fn into_vec(self) -> Vec<String> {
        match self {
            Self::One(value) => vec![value],
            Self::Many(values) => values,
        }
    }
}
