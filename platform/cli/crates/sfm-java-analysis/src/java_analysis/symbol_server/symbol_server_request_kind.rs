#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SymbolServerRequestKind {
    Definition,
    UsageAtPosition,
    JavaInteractionMap,
}
