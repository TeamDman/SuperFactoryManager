#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SymbolServerPhase {
    AwaitingHello,
    Ready,
    Draining,
    Closed,
}
