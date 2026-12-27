//! Stringized annotation parsing and sub-AST recording for `ruff_tree`.

use super::super::super::types::{
    AnnotationIdx, AnnotationOrigin, AnnotationSource, DecodedAnnotationText, PackedOrigin,
    ParsedAnnotation, ScopedSpan, SourceText, SpanKey, StringAnnotations,
};
use super::{NestingDepth, OuterSpan, visit_ann_expr};
use ruff_python_ast::{ExprStringLiteral, StringFlags as _, StringLiteral};
use ruff_text_size::Ranged as _;
use ryo_language::{ByteSpan, Offset};

/// Unquoted inner slice of a single-part string literal inside its source buffer.
#[derive(Clone, Copy)]
enum RawInner<'a> {
    /// Slice bounds invalid or unavailable.
    Absent,
    /// Exact unquoted slice inside the source buffer.
    Slice(SourceText<'a>),
}

/// Insert `entry` into `out`, updating root/child indices, and return its assigned `AnnotationIdx`.
fn push_annotation_entry(
    key: ScopedSpan,
    origin: AnnotationOrigin,
    entry: ParsedAnnotation,
    out: &mut StringAnnotations,
) -> AnnotationIdx {
    let idx = AnnotationIdx(out.entries.len());
    out.entries.push(entry);
    out.sub_children.push(Vec::new());
    match origin {
        AnnotationOrigin::Main => out.main_roots.push(idx),
        AnnotationOrigin::SubAst(parent_idx) => {
            if let Some(children) = out.sub_children.get_mut(parent_idx.0) {
                children.push(idx);
            }
        }
    }
    if let Some(prev) = out.by_span.insert(key, idx) {
        debug_assert!(
            prev.0 < out.entries.len(),
            "replaced annotation index must stay in bounds",
        );
    }
    idx
}

/// Parse one PEP 484 stringized annotation literal and record its sub-AST into `out`.
pub(super) fn parse_and_record(
    lit: &ExprStringLiteral,
    source: SourceText<'_>,
    origin: AnnotationOrigin,
    outer: OuterSpan,
    depth: NestingDepth,
    out: &mut StringAnnotations,
) {
    let key = ScopedSpan {
        origin: PackedOrigin::from_origin(origin),
        span: SpanKey::from(lit.range()),
    };
    if out.by_span.contains_key(&key) {
        return;
    }
    let outer_span = match outer {
        OuterSpan::Decoded(span) => span,
        OuterSpan::Direct => ByteSpan {
            start: Offset::from(lit.start().to_u32()),
            end: Offset::from(lit.end().to_u32()),
        },
    };
    let parent_span = ByteSpan {
        start: Offset::from(lit.start().to_u32()),
        end: Offset::from(lit.end().to_u32()),
    };
    let entry = if matches!(outer, OuterSpan::Direct)
        && !lit.value.is_implicit_concatenated()
        && let Some(part) = lit.value.iter().next()
        && let RawInner::Slice(raw_inner) = raw_string_inner(source, part)
        && raw_inner.0 == lit.value.to_str()
    {
        let Ok(parsed) = ruff_python_parser::parse_string_annotation(source.0, part) else {
            return;
        };
        if !parsed.errors().is_empty() {
            return;
        }
        ParsedAnnotation {
            parsed,
            source: AnnotationSource::Direct,
            parent_origin: origin,
            parent_span,
        }
    } else {
        let decoded = DecodedAnnotationText(lit.value.to_str().into());
        let Ok(parsed) = ruff_python_parser::parse_expression(decoded.0.as_ref()) else {
            return;
        };
        if !parsed.errors().is_empty() {
            return;
        }
        ParsedAnnotation {
            parsed,
            source: AnnotationSource::Decoded {
                text: decoded,
                outer_span,
            },
            parent_origin: origin,
            parent_span,
        }
    };
    let idx = push_annotation_entry(key, origin, entry, out);
    let sub_origin = AnnotationOrigin::SubAst(idx);
    let Some(recorded) = out.entries.get(idx.0) else {
        return;
    };
    let sub_expr = recorded.parsed.expr().clone();
    match &recorded.source {
        AnnotationSource::Direct => {
            visit_ann_expr(
                &sub_expr,
                source,
                sub_origin,
                OuterSpan::Direct,
                NestingDepth(depth.0 + 1),
                out,
            );
        }
        AnnotationSource::Decoded {
            text,
            outer_span: decoded_span,
        } => {
            let owned = text.clone();
            let span = *decoded_span;
            visit_ann_expr(
                &sub_expr,
                SourceText(owned.0.as_ref()),
                sub_origin,
                OuterSpan::Decoded(span),
                NestingDepth(depth.0 + 1),
                out,
            );
        }
    }
}

/// Slice the unquoted raw bytes of a single-part string literal inside `source`.
fn raw_string_inner<'a>(source: SourceText<'a>, part: &StringLiteral) -> RawInner<'a> {
    let Some(start) = part
        .start()
        .to_usize()
        .checked_add(part.flags.opener_len().to_usize())
    else {
        return RawInner::Absent;
    };
    let Some(end) = part
        .end()
        .to_usize()
        .checked_sub(part.flags.closer_len().to_usize())
    else {
        return RawInner::Absent;
    };
    match source.0.get(start..end) {
        Some(slice) => RawInner::Slice(SourceText(slice)),
        None => RawInner::Absent,
    }
}
