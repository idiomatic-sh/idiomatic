//! Lazy on-demand Python `QualifiedName` prefix table and chain formatter.

use super::super::constants::{BUILTIN_MODULE, RELATIVE_IMPORT_PREFIX};
use super::super::types::{AnnotationOrigin, FactBytesLookup, QualifiedText, ScopedSpan, SpanKey};
use super::semantic_types::{self, QualMatch, QualPrefix, SemanticTarget};
use compact_str::CompactString;
use ruff_python_ast::{AnyNodeRef, Expr, ExprContext, ExprName, NodeKind as RuffNodeKind};
use ruff_python_semantic::{
    BindingId, BindingKind, FromImport, Import, SemanticModel, SubmoduleImport,
};
use ruff_text_size::Ranged as _;
use rustc_hash::FxHashMap;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;

/// Interned per-binding qualified prefixes built once over `SemanticModel::bindings`.
pub(super) struct BindingQualTable {
    /// Prefix tag indexed by `BindingId::index()`.
    pub(super) by_binding: Vec<QualPrefix>,
    /// Deduplicated dotted import prefix strings.
    pub(super) prefixes: Vec<QualifiedText>,
}

/// Precompute compact `QualPrefix` per `BindingId` (only formats the ~15 imports in a file).
pub(super) fn build_binding_qual_table(semantic: &SemanticModel<'_>) -> BindingQualTable {
    let mut by_binding = vec![QualPrefix::None; semantic.bindings.len()];
    let mut prefixes: Vec<QualifiedText> = Vec::new();
    let mut intern_map: FxHashMap<QualifiedText, u32> = FxHashMap::default();
    let mut intern = |text: QualifiedText| -> QualPrefix {
        if let Some(&idx) = intern_map.get(&text) {
            return QualPrefix::Import(idx);
        }
        let Ok(idx) = u32::try_from(prefixes.len()) else {
            return QualPrefix::None;
        };
        prefixes.push(text.clone());
        let prev = intern_map.insert(text, idx);
        debug_assert!(prev.is_none(), "freshly interned import prefix is unique");
        QualPrefix::Import(idx)
    };
    for idx in 0..semantic.bindings.len() {
        let Ok(raw_id) = u32::try_from(idx) else {
            break;
        };
        let bid = BindingId::from_u32(raw_id);
        let kind = &semantic.binding(bid).kind;
        let prefix = if let BindingKind::Import(Import { qualified_name }) = kind {
            intern(semantic_types::format_qualified_name(qualified_name))
        } else if let BindingKind::SubmoduleImport(SubmoduleImport { qualified_name }) = kind {
            match qualified_name.segments().first() {
                Some(&first) => intern(QualifiedText(CompactString::from(first))),
                None => QualPrefix::None,
            }
        } else if let BindingKind::FromImport(FromImport { qualified_name }) = kind {
            if qualified_name.segments().first().copied() == Some(RELATIVE_IMPORT_PREFIX) {
                QualPrefix::None
            } else {
                intern(semantic_types::format_qualified_name(qualified_name))
            }
        } else if matches!(kind, BindingKind::Builtin) {
            QualPrefix::Builtin
        } else if let BindingKind::Global(Some(target)) | BindingKind::Nonlocal(target, _) = kind {
            by_binding
                .get(target.index())
                .copied()
                .unwrap_or(QualPrefix::None)
        } else {
            QualPrefix::None
        };
        if let Some(slot) = by_binding.get_mut(idx) {
            *slot = prefix;
        }
    }
    BindingQualTable {
        by_binding,
        prefixes,
    }
}

/// Format a resolved `QualPrefix` + root name + attribute segments into a dotted `QualifiedText`.
pub(super) fn format_chain_with_prefix(
    prefix: QualPrefix,
    head_name: &str,
    attrs: &[&str],
    import_prefixes: &[QualifiedText],
) -> QualMatch {
    match prefix {
        QualPrefix::None => QualMatch::Absent,
        QualPrefix::Builtin => {
            let len = BUILTIN_MODULE.len()
                + 1
                + head_name.len()
                + attrs.iter().map(|part| part.len() + 1).sum::<usize>();
            let mut out = CompactString::with_capacity(len);
            out.push_str(BUILTIN_MODULE);
            out.push('.');
            out.push_str(head_name);
            for part in attrs {
                out.push('.');
                out.push_str(part);
            }
            QualMatch::Found(QualifiedText(out))
        }
        QualPrefix::Import(idx) => {
            let Some(base) = usize::try_from(idx)
                .ok()
                .and_then(|pos| import_prefixes.get(pos))
            else {
                return QualMatch::Absent;
            };
            if attrs.is_empty() {
                return QualMatch::Found(base.clone());
            }
            let len = base.0.len() + attrs.iter().map(|part| part.len() + 1).sum::<usize>();
            let mut out = CompactString::with_capacity(len);
            out.push_str(base.0.as_str());
            for part in attrs {
                out.push('.');
                out.push_str(part);
            }
            QualMatch::Found(QualifiedText(out))
        }
    }
}

/// Compute two bit positions in a 256-bit bloom filter for an identifier name.
#[inline]
pub(super) fn bloom_bits(name: &str) -> (usize, u64, usize, u64) {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in name.as_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let hash2 = hash.rotate_right(17).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let bit1 = usize::try_from(hash & 255).unwrap_or(0);
    let bit2 = usize::try_from(hash2 & 255).unwrap_or(0);
    (
        bit1 >> 6,
        1_u64 << (bit1 & 63),
        bit2 >> 6,
        1_u64 << (bit2 & 63),
    )
}

/// Insert an identifier name into the 256-bit qualified-name head bloom filter.
#[inline]
pub(super) fn bloom_insert(bloom: &mut [u64; 4], name: &str) {
    let (w1, m1, w2, m2) = bloom_bits(name);
    if let Some(slot) = bloom.get_mut(w1) {
        *slot |= m1;
    }
    if let Some(slot) = bloom.get_mut(w2) {
        *slot |= m2;
    }
}

/// Test whether `name` may have a non-empty `QualPrefix` in this module.
#[inline]
pub(super) fn bloom_may_contain(bloom: &[u64; 4], name: &str) -> Flag {
    let (w1, m1, w2, m2) = bloom_bits(name);
    let hit1 = bloom.get(w1).is_some_and(|word| (*word & m1) != 0);
    let hit2 = bloom.get(w2).is_some_and(|word| (*word & m2) != 0);
    if hit1 && hit2 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Decomposed head identifier and attribute chain for a load expression.
struct QualChainParts<'ast> {
    /// Root `ExprName` load at the base of the chain.
    head: &'ast ExprName,
    /// Inline buffer for up to 8 attribute segments in source order.
    attrs_stack: [&'ast str; 8],
    /// Count of valid segments in `attrs_stack` when `attrs_overflow` is empty.
    attrs_len: usize,
    /// Heap fallback when attribute depth exceeds 8.
    attrs_overflow: Vec<&'ast str>,
}

/// Outcome of decomposing an AST node into a loadable `QualChainParts`.
enum ChainDecompose<'ast> {
    /// Node is not a loadable `ExprName` or `ExprAttribute` chain.
    Absent,
    /// Node decomposed into root `ExprName` plus attribute segments.
    Found(QualChainParts<'ast>),
}

/// Decompose a `Load`-context `ExprName` or `ExprAttribute` chain without heap allocation on shallow chains.
fn decompose_chain(ast: AnyNodeRef<'_>) -> ChainDecompose<'_> {
    if let AnyNodeRef::ExprName(name) = ast {
        if !matches!(name.ctx, ExprContext::Load) {
            return ChainDecompose::Absent;
        }
        return ChainDecompose::Found(QualChainParts {
            head: name,
            attrs_stack: [""; 8],
            attrs_len: 0_usize,
            attrs_overflow: Vec::new(),
        });
    }
    if let AnyNodeRef::ExprAttribute(attr) = ast {
        if !matches!(attr.ctx, ExprContext::Load) {
            return ChainDecompose::Absent;
        }
        let mut stack = [""; 8];
        let mut len = 1_usize;
        let mut overflow: Vec<&str> = Vec::new();
        if let Some(first) = stack.first_mut() {
            *first = attr.attr.as_str();
        }
        let mut cur: &Expr = attr.value.as_ref();
        while let Expr::Attribute(inner) = cur {
            if overflow.is_empty()
                && let Some(slot) = stack.get_mut(len)
            {
                *slot = inner.attr.as_str();
                len += 1;
            } else {
                if overflow.is_empty() {
                    overflow.extend_from_slice(stack.get(..len).unwrap_or_default());
                }
                overflow.push(inner.attr.as_str());
            }
            cur = inner.value.as_ref();
        }
        let Expr::Name(head) = cur else {
            return ChainDecompose::Absent;
        };
        if !matches!(head.ctx, ExprContext::Load) {
            return ChainDecompose::Absent;
        }
        if overflow.is_empty() {
            if let Some(used) = stack.get_mut(..len) {
                used.reverse();
            }
        } else {
            overflow.reverse();
        }
        return ChainDecompose::Found(QualChainParts {
            head,
            attrs_stack: stack,
            attrs_len: len,
            attrs_overflow: overflow,
        });
    }
    ChainDecompose::Absent
}

/// Copy `segments` separated by `.` into a stack buffer when total length fits in 128 bytes, else heap.
fn emit_dotted_bytes<R>(
    head_parts: &[&[u8]],
    attrs: &[&str],
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesLookup<R> {
    let head_len: usize = head_parts.iter().map(|part| part.len()).sum::<usize>()
        + head_parts.len().saturating_sub(1);
    let attrs_len: usize = attrs.iter().map(|part| part.len() + 1).sum();
    let total = head_len + attrs_len;
    if total <= 128 {
        let mut buf = [0_u8; 128];
        let mut pos = 0_usize;
        for (idx, part) in head_parts.iter().enumerate() {
            if idx > 0 {
                if let Some(dot) = buf.get_mut(pos) {
                    *dot = b'.';
                }
                pos += 1;
            }
            if let Some(dest) = buf.get_mut(pos..pos + part.len()) {
                dest.copy_from_slice(part);
            }
            pos += part.len();
        }
        for part in attrs {
            if let Some(dot) = buf.get_mut(pos) {
                *dot = b'.';
            }
            pos += 1;
            let bytes = part.as_bytes();
            if let Some(dest) = buf.get_mut(pos..pos + bytes.len()) {
                dest.copy_from_slice(bytes);
            }
            pos += bytes.len();
        }
        return FactBytesLookup::Found(inspect(buf.get(..pos).unwrap_or_default()));
    }
    let mut out = Vec::with_capacity(total);
    for (idx, part) in head_parts.iter().enumerate() {
        if idx > 0 {
            out.push(b'.');
        }
        out.extend_from_slice(part);
    }
    for part in attrs {
        out.push(b'.');
        out.extend_from_slice(part.as_bytes());
    }
    FactBytesLookup::Found(inspect(&out))
}

/// Resolve `SyntaxProperty::QualifiedName` into borrowed UTF-8 bytes using a stack buffer (zero heap alloc on common chains).
pub(super) fn with_ast_qualified_bytes<R>(
    ast: AnyNodeRef<'_>,
    origin: AnnotationOrigin,
    import_prefixes: &[QualifiedText],
    qual_head_bloom: &[u64; 4],
    lookup_prefix: impl Fn(SemanticTarget) -> QualPrefix,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesLookup<R> {
    let ChainDecompose::Found(parts) = decompose_chain(ast) else {
        return FactBytesLookup::Absent;
    };
    if bloom_may_contain(qual_head_bloom, parts.head.id.as_str()) == Flag::Lowered {
        return FactBytesLookup::Absent;
    }
    let head_key = SemanticTarget {
        span: ScopedSpan {
            origin,
            span: SpanKey::from(parts.head.range()),
        },
        kind: RuffNodeKind::ExprName,
    };
    let prefix = lookup_prefix(head_key);
    let attrs: &[&str] = if parts.attrs_overflow.is_empty() {
        parts.attrs_stack.get(..parts.attrs_len).unwrap_or_default()
    } else {
        &parts.attrs_overflow
    };
    match prefix {
        QualPrefix::None => FactBytesLookup::Absent,
        QualPrefix::Import(idx) if attrs.is_empty() => usize::try_from(idx)
            .ok()
            .and_then(|pos| import_prefixes.get(pos))
            .map_or(FactBytesLookup::Absent, |base| {
                FactBytesLookup::Found(inspect(base.0.as_bytes()))
            }),
        QualPrefix::Import(idx) => {
            let Some(base) = usize::try_from(idx)
                .ok()
                .and_then(|pos| import_prefixes.get(pos))
                .map(|entry| entry.0.as_bytes())
            else {
                return FactBytesLookup::Absent;
            };
            emit_dotted_bytes(&[base], attrs, inspect)
        }
        QualPrefix::Builtin => emit_dotted_bytes(
            &[BUILTIN_MODULE.as_bytes(), parts.head.id.as_str().as_bytes()],
            attrs,
            inspect,
        ),
    }
}

/// Resolve `SyntaxProperty::QualifiedName` lazily from an `ExprName` or `ExprAttribute` AST node.
pub(super) fn resolve_ast_qualified(
    ast: AnyNodeRef<'_>,
    origin: AnnotationOrigin,
    import_prefixes: &[QualifiedText],
    lookup_prefix: impl Fn(SemanticTarget) -> QualPrefix,
) -> SyntaxValue {
    let ChainDecompose::Found(parts) = decompose_chain(ast) else {
        return SyntaxValue::Absent;
    };
    let head_key = SemanticTarget {
        span: ScopedSpan {
            origin,
            span: SpanKey::from(parts.head.range()),
        },
        kind: RuffNodeKind::ExprName,
    };
    let prefix = lookup_prefix(head_key);
    if prefix == QualPrefix::None {
        return SyntaxValue::Absent;
    }
    let attrs: &[&str] = if parts.attrs_overflow.is_empty() {
        parts.attrs_stack.get(..parts.attrs_len).unwrap_or_default()
    } else {
        &parts.attrs_overflow
    };
    match format_chain_with_prefix(prefix, parts.head.id.as_str(), attrs, import_prefixes) {
        QualMatch::Found(text) => SyntaxValue::Text(text.0.as_str().into()),
        QualMatch::Absent => SyntaxValue::Absent,
    }
}
