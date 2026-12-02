use crate::java_analysis::JavaSourceSpanOutput;
use crate::java_analysis::JavaSymbolIdentityOutput;

pub(super) fn symbol_retained_bytes(symbol: &JavaSymbolIdentityOutput) -> usize {
    size_of::<JavaSymbolIdentityOutput>()
        .saturating_add(symbol.owner.capacity())
        .saturating_add(symbol.name.capacity())
        .saturating_add(symbol.descriptor.as_ref().map_or(0, String::capacity))
        .saturating_add(symbol.qualified_name.capacity())
}

pub(super) fn span_retained_bytes(span: &JavaSourceSpanOutput) -> usize {
    size_of::<JavaSourceSpanOutput>()
        .saturating_add(span.path.capacity())
        .saturating_add(span.source_set.capacity())
        .saturating_add(span.source_hash.capacity())
}
