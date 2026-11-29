//! SFM templates read typed fields through Facet. Only an explicit SFM marker
//! or a directive expression is interpreted; source-language braces stay literal.

mod bindings;
mod condition;

pub use bindings::Bindings;
pub use bindings::INTERPOLATION_PREFIX;
pub use condition::Condition;

pub fn is_field_path(path: &str) -> bool {
    path.split('.').all(is_identifier)
}

fn is_identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}
