//! PEP 484 stringized type-annotation sub-AST collection entry points for `ruff_tree`.

use super::super::constants::{
    TYPING_CAST, TYPING_NAMED_TUPLE, TYPING_NEW_TYPE, TYPING_PARAM_SPEC, TYPING_TYPE_ALIAS_TYPE,
    TYPING_TYPE_VAR, TYPING_TYPED_DICT,
};
use super::super::types::{
    AnnotationLookup, AnnotationOrigin, PackedOrigin, ScopedSpan, SourceText, SpanKey,
};
use super::annotations_parse::{self, AnnotationCollector};
use super::dismantle::StringAnnotations;
use ruff_python_ast::Mod;

/// Look up the parsed annotation sub-AST for an `ExprStringLiteral` at `(origin, span)`.
pub(in super::super) fn lookup(
    annotations: &StringAnnotations,
    origin: AnnotationOrigin,
    span: SpanKey,
) -> AnnotationLookup {
    if annotations.by_span.is_empty() {
        return AnnotationLookup::Absent;
    }
    match annotations.by_span.get(&ScopedSpan {
        origin: PackedOrigin::from(origin),
        span,
    }) {
        Some(&idx) => AnnotationLookup::Found(idx),
        None => AnnotationLookup::Absent,
    }
}

/// Collect all valid PEP 484 stringized type-annotation sub-ASTs in a `.py` module.
pub(in super::super) fn collect_module_annotations(
    module: &Mod,
    source: SourceText<'_>,
) -> StringAnnotations {
    if !source.0.contains('"') && !source.0.contains('\'') {
        return empty();
    }
    let mut collector = if source.0.contains(TYPING_CAST)
        || source.0.contains(TYPING_TYPE_VAR)
        || source.0.contains(TYPING_TYPE_ALIAS_TYPE)
        || source.0.contains(TYPING_NEW_TYPE)
        || source.0.contains(TYPING_NAMED_TUPLE)
        || source.0.contains(TYPING_TYPED_DICT)
        || source.0.contains(TYPING_PARAM_SPEC)
    {
        AnnotationCollector::for_module_typing(source)
    } else {
        AnnotationCollector::for_module_plain(source)
    };
    collector.visit_module(module);
    collector.finalize()
}

/// Collect all valid PEP 484 stringized type-annotation sub-ASTs in a `.pyi` stub file.
pub(in super::super) fn collect_stub_annotations(
    module: &Mod,
    source: SourceText<'_>,
) -> StringAnnotations {
    if !source.0.contains('"') && !source.0.contains('\'') {
        return empty();
    }
    let mut collector = AnnotationCollector::for_stub(source);
    collector.visit_module(module);
    collector.finalize()
}

/// Allocate an empty per-file table of parsed PEP 484 stringized annotation sub-ASTs.
pub(in super::super) fn empty() -> StringAnnotations {
    annotations_parse::empty()
}
