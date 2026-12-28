//! Lazy on-demand Python `QualifiedName` chain formatter and bloom filter.

use super::super::constants::BUILTIN_MODULE;
use super::super::types::{
    AnnotationOrigin, FactBytesLookup, IdentSlice, PackedOrigin, QualifiedText, ScopedSpan, SpanKey,
};
use super::semantic_types::{
    ImportPrefixEntry, QualMatch, QualPrefix, QualPrefixKind, SemanticTarget,
};
use compact_str::CompactString;
use ruff_python_ast::{AnyNodeRef, Expr, ExprContext, ExprName, NodeKind as RuffNodeKind};
use ruff_text_size::Ranged as _;
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;

/// Check whether `prefix` resolves to a live import or builtin entry without allocating.
pub(super) fn has_valid_prefix(
    prefix: QualPrefix,
    module_prefixes: &[Box<str>],
    import_prefixes: &[ImportPrefixEntry],
) -> Flag {
    match prefix.decode() {
        QualPrefixKind::None => Flag::Lowered,
        QualPrefixKind::Builtin => Flag::Raised,
        QualPrefixKind::Import(idx) => {
            let Some(entry) = usize::try_from(idx)
                .ok()
                .and_then(|pos| import_prefixes.get(pos))
            else {
                return Flag::Lowered;
            };
            let mod_id = match entry {
                ImportPrefixEntry::Module(id)
                | ImportPrefixEntry::FromMember { module: id, .. } => *id,
            };
            if usize::try_from(mod_id.0).is_ok_and(|pos| pos < module_prefixes.len()) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
    }
}

/// Render a structured `(prefix, tail)` binding target directly into caller-owned `out` bytes.
///
/// For `QualPrefix::NONE`, `tail` is a direct un-prefixed identifier (`MyClass`).
/// For `QualPrefix::BUILTIN`, renders `builtins.<tail>`.
/// For `QualPrefix::Import`, renders `<module>[.<member>][.<tail>]`.
pub(super) fn render_prefix_tail_into(
    prefix: QualPrefix,
    tail: &str,
    module_prefixes: &[Box<str>],
    import_prefixes: &[ImportPrefixEntry],
    out: &mut Vec<u8>,
) -> Result<Flag, WalkError> {
    match prefix.decode() {
        QualPrefixKind::None => {
            out.extend_from_slice(tail.as_bytes());
            Ok(Flag::Raised)
        }
        QualPrefixKind::Builtin => {
            out.reserve(BUILTIN_MODULE.len() + 1_usize + tail.len());
            out.extend_from_slice(BUILTIN_MODULE.as_bytes());
            if !tail.is_empty() {
                out.push(b'.');
                out.extend_from_slice(tail.as_bytes());
            }
            Ok(Flag::Raised)
        }
        QualPrefixKind::Import(idx) => {
            let Some(entry) = usize::try_from(idx)
                .ok()
                .and_then(|pos| import_prefixes.get(pos))
            else {
                return Err(WalkError::Library);
            };
            match entry {
                ImportPrefixEntry::Module(mod_id) => {
                    let Some(base) = usize::try_from(mod_id.0)
                        .ok()
                        .and_then(|pos| module_prefixes.get(pos))
                    else {
                        return Err(WalkError::Library);
                    };
                    out.reserve(base.len() + usize::from(!tail.is_empty()) + tail.len());
                    out.extend_from_slice(base.as_bytes());
                    if !tail.is_empty() {
                        out.push(b'.');
                        out.extend_from_slice(tail.as_bytes());
                    }
                    Ok(Flag::Raised)
                }
                ImportPrefixEntry::FromMember { module, member } => {
                    let Some(base) = usize::try_from(module.0)
                        .ok()
                        .and_then(|pos| module_prefixes.get(pos))
                    else {
                        return Err(WalkError::Library);
                    };
                    out.reserve(
                        base.len()
                            + 1_usize
                            + member.len()
                            + usize::from(!tail.is_empty())
                            + tail.len(),
                    );
                    out.extend_from_slice(base.as_bytes());
                    out.push(b'.');
                    out.extend_from_slice(member.as_bytes());
                    if !tail.is_empty() {
                        out.push(b'.');
                        out.extend_from_slice(tail.as_bytes());
                    }
                    Ok(Flag::Raised)
                }
            }
        }
    }
}

/// Format a structured `(prefix, tail)` binding target into an owned `SyntaxValue::Text` on demand.
pub(super) fn format_prefix_tail_value(
    prefix: QualPrefix,
    tail: &str,
    module_prefixes: &[Box<str>],
    import_prefixes: &[ImportPrefixEntry],
) -> Result<SyntaxValue, WalkError> {
    match prefix.decode() {
        QualPrefixKind::None => Ok(SyntaxValue::Text(tail.into())),
        QualPrefixKind::Builtin => {
            let mut out = CompactString::with_capacity(BUILTIN_MODULE.len() + 1_usize + tail.len());
            out.push_str(BUILTIN_MODULE);
            if !tail.is_empty() {
                out.push('.');
                out.push_str(tail);
            }
            Ok(SyntaxValue::Text(out.as_str().into()))
        }
        QualPrefixKind::Import(idx) => {
            let Some(entry) = usize::try_from(idx)
                .ok()
                .and_then(|pos| import_prefixes.get(pos))
            else {
                return Err(WalkError::Library);
            };
            match entry {
                ImportPrefixEntry::Module(mod_id) => {
                    let Some(base) = usize::try_from(mod_id.0)
                        .ok()
                        .and_then(|pos| module_prefixes.get(pos))
                    else {
                        return Err(WalkError::Library);
                    };
                    if tail.is_empty() {
                        return Ok(SyntaxValue::Text(base.as_ref().into()));
                    }
                    let mut out = CompactString::with_capacity(base.len() + 1_usize + tail.len());
                    out.push_str(base);
                    out.push('.');
                    out.push_str(tail);
                    Ok(SyntaxValue::Text(out.as_str().into()))
                }
                ImportPrefixEntry::FromMember { module, member } => {
                    let Some(base) = usize::try_from(module.0)
                        .ok()
                        .and_then(|pos| module_prefixes.get(pos))
                    else {
                        return Err(WalkError::Library);
                    };
                    let extra = if tail.is_empty() {
                        0_usize
                    } else {
                        1_usize + tail.len()
                    };
                    let mut out =
                        CompactString::with_capacity(base.len() + 1_usize + member.len() + extra);
                    out.push_str(base);
                    out.push('.');
                    out.push_str(member.as_str());
                    if !tail.is_empty() {
                        out.push('.');
                        out.push_str(tail);
                    }
                    Ok(SyntaxValue::Text(out.as_str().into()))
                }
            }
        }
    }
}

/// Format a resolved `QualPrefix` + root name + attribute segments into a dotted `QualifiedText`.
pub(super) fn format_chain_with_prefix(
    prefix: QualPrefix,
    head_name: &str,
    attrs: &[&str],
    module_prefixes: &[Box<str>],
    import_prefixes: &[ImportPrefixEntry],
) -> QualMatch {
    match prefix.decode() {
        QualPrefixKind::None => QualMatch::Absent,
        QualPrefixKind::Builtin => {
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
        QualPrefixKind::Import(idx) => {
            let Some(entry) = usize::try_from(idx)
                .ok()
                .and_then(|pos| import_prefixes.get(pos))
            else {
                return QualMatch::Absent;
            };
            match entry {
                ImportPrefixEntry::Module(mod_id) => {
                    let Some(base) = usize::try_from(mod_id.0)
                        .ok()
                        .and_then(|pos| module_prefixes.get(pos))
                    else {
                        return QualMatch::Absent;
                    };
                    let len = base.len() + attrs.iter().map(|part| part.len() + 1).sum::<usize>();
                    let mut out = CompactString::with_capacity(len);
                    out.push_str(base);
                    for part in attrs {
                        out.push('.');
                        out.push_str(part);
                    }
                    QualMatch::Found(QualifiedText(out))
                }
                ImportPrefixEntry::FromMember { module, member } => {
                    let Some(base) = usize::try_from(module.0)
                        .ok()
                        .and_then(|pos| module_prefixes.get(pos))
                    else {
                        return QualMatch::Absent;
                    };
                    let len = base.len()
                        + 1
                        + member.len()
                        + attrs.iter().map(|part| part.len() + 1).sum::<usize>();
                    let mut out = CompactString::with_capacity(len);
                    out.push_str(base);
                    out.push('.');
                    out.push_str(member.as_str());
                    for part in attrs {
                        out.push('.');
                        out.push_str(part);
                    }
                    QualMatch::Found(QualifiedText(out))
                }
            }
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

impl<'ast> QualChainParts<'ast> {
    /// Borrow the attribute segments in source order.
    fn attrs(&self) -> &[&'ast str] {
        if self.attrs_overflow.is_empty() {
            match self.attrs_stack.get(..self.attrs_len) {
                Some(slice) => slice,
                None => &[],
            }
        } else {
            &self.attrs_overflow
        }
    }
}

/// Root identifier of a `Load`-context `ExprName` or `ExprAttribute` chain.
#[derive(Clone, Copy)]
pub(in super::super) enum LoadHead<'ast> {
    /// Node is not a `Load`-context identifier or dotted attribute chain rooted at a `Load` name.
    Absent,
    /// Root identifier slice at the base of the `Load` chain.
    Name(IdentSlice<'ast>),
}

/// Extract the root `ExprName` identifier of a `Load`-context name/attribute chain in O(depth) with zero allocation.
#[inline]
pub(in super::super) fn load_chain_head(ast: AnyNodeRef<'_>) -> LoadHead<'_> {
    if let AnyNodeRef::ExprName(name) = ast {
        return if matches!(name.ctx, ExprContext::Load) {
            LoadHead::Name(IdentSlice(name.id.as_str()))
        } else {
            LoadHead::Absent
        };
    }
    let AnyNodeRef::ExprAttribute(attr) = ast else {
        return LoadHead::Absent;
    };
    if !matches!(attr.ctx, ExprContext::Load) {
        return LoadHead::Absent;
    }
    let mut cur: &Expr = attr.value.as_ref();
    while let Expr::Attribute(inner) = cur {
        cur = inner.value.as_ref();
    }
    if let Expr::Name(head) = cur
        && matches!(head.ctx, ExprContext::Load)
    {
        LoadHead::Name(IdentSlice(head.id.as_str()))
    } else {
        LoadHead::Absent
    }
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
        if let Some(first) = stack.first_mut() {
            *first = attr.attr.as_str();
        }
        let mut cur: &Expr = attr.value.as_ref();
        while let Expr::Attribute(inner) = cur {
            if let Some(slot) = stack.get_mut(len) {
                *slot = inner.attr.as_str();
                len += 1;
                cur = inner.value.as_ref();
            } else {
                break;
            }
        }
        let mut overflow: Vec<&str> = if matches!(cur, Expr::Attribute(_)) {
            let mut vec = Vec::with_capacity(16);
            vec.extend_from_slice(&stack);
            while let Expr::Attribute(inner) = cur {
                vec.push(inner.attr.as_str());
                cur = inner.value.as_ref();
            }
            vec
        } else {
            Vec::new()
        };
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
        return match buf.get(..pos) {
            Some(slice) => FactBytesLookup::Found(inspect(slice)),
            None => FactBytesLookup::Absent,
        };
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
    module_prefixes: &[Box<str>],
    import_prefixes: &[ImportPrefixEntry],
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
            origin: PackedOrigin::from_origin(origin),
            span: SpanKey::from(parts.head.range()),
        },
        kind: RuffNodeKind::ExprName,
    };
    let prefix = lookup_prefix(head_key);
    let attrs = parts.attrs();
    match prefix.decode() {
        QualPrefixKind::None => FactBytesLookup::Absent,
        QualPrefixKind::Import(idx) => {
            let Some(entry) = usize::try_from(idx)
                .ok()
                .and_then(|pos| import_prefixes.get(pos))
            else {
                return FactBytesLookup::Absent;
            };
            match entry {
                ImportPrefixEntry::Module(mod_id) => {
                    let Some(base) = usize::try_from(mod_id.0)
                        .ok()
                        .and_then(|pos| module_prefixes.get(pos))
                    else {
                        return FactBytesLookup::Absent;
                    };
                    if attrs.is_empty() {
                        FactBytesLookup::Found(inspect(base.as_bytes()))
                    } else {
                        emit_dotted_bytes(&[base.as_bytes()], attrs, inspect)
                    }
                }
                ImportPrefixEntry::FromMember { module, member } => {
                    let Some(base) = usize::try_from(module.0)
                        .ok()
                        .and_then(|pos| module_prefixes.get(pos))
                    else {
                        return FactBytesLookup::Absent;
                    };
                    emit_dotted_bytes(&[base.as_bytes(), member.as_bytes()], attrs, inspect)
                }
            }
        }
        QualPrefixKind::Builtin => emit_dotted_bytes(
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
    module_prefixes: &[Box<str>],
    import_prefixes: &[ImportPrefixEntry],
    lookup_prefix: impl Fn(SemanticTarget) -> QualPrefix,
) -> SyntaxValue {
    let ChainDecompose::Found(parts) = decompose_chain(ast) else {
        return SyntaxValue::Absent;
    };
    let head_key = SemanticTarget {
        span: ScopedSpan {
            origin: PackedOrigin::from_origin(origin),
            span: SpanKey::from(parts.head.range()),
        },
        kind: RuffNodeKind::ExprName,
    };
    let prefix = lookup_prefix(head_key);
    if prefix == QualPrefix::NONE {
        return SyntaxValue::Absent;
    }
    let attrs = parts.attrs();
    match format_chain_with_prefix(
        prefix,
        parts.head.id.as_str(),
        attrs,
        module_prefixes,
        import_prefixes,
    ) {
        QualMatch::Found(text) => SyntaxValue::Text(text.0.as_str().into()),
        QualMatch::Absent => SyntaxValue::Absent,
    }
}
