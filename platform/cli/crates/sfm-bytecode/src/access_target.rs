/// Target symbol referenced by a single `AccessTransformer` rule (using JVM internal `/` class names).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum AccessTarget {
    Class,
    InnerClass(String),
    Field(String),
    Method { name: String, descriptor: String },
    WildcardFields,
    WildcardMethods,
}
