//! Lazy on-demand Python `QualifiedName` chain formatter and bloom filter.

use super::super::constants::{BUILTIN_MODULE, EMPTY_STR};
use super::super::types::{
    AnnotationOrigin, FactBytesSlice, IdentSlice, PackedOrigin, QualifiedText, RenderBuf,
    ScopedSpan, SpanKey, TextScratch,
};
use super::semantic_types::{
    FinalOcc, ImportPrefixEntry, ImportPrefixIdx, ModulePrefixId, ModulePrefixText, QualHeadBloom,
    QualPrefix, QualPrefixKind, SemanticTarget, TailText,
};
use compact_str::CompactString;
use ruff_python_ast::{AnyNodeRef, Expr, ExprContext, ExprName, NodeKind as RuffNodeKind};
use ruff_text_size::Ranged as _;
use rustc_hash::FxHashMap;
use ryo_language::Flag;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;

/// Closed lookup result for lazy qualified-name resolution.
enum QualMatch {
    /// Expression has no imported or builtin qualified name.
    Absent,
    /// Resolved dotted qualified name.
    Found(QualifiedText),
}

/// Word index `0..4` into [`QualHeadBloom`].
#[derive(Clone, Copy)]
#[repr(transparent)]
struct BloomWordIdx(usize);

/// Single-bit word mask inside [`QualHeadBloom`].
#[derive(Clone, Copy)]
#[repr(transparent)]
struct BloomMask(u64);

/// Two word/mask probes computed for one identifier name in [`QualHeadBloom`].
#[derive(Clone, Copy)]
struct BloomBits {
    /// First word index (`0..4`).
    w1: BloomWordIdx,
    /// First single-bit mask.
    m1: BloomMask,
    /// Second word index (`0..4`).
    w2: BloomWordIdx,
    /// Second single-bit mask.
    m2: BloomMask,
}

/// Count of inline attribute segments stored in [`QualChainParts::attrs_stack`].
#[derive(Clone, Copy)]
#[repr(transparent)]
struct AttrCount(usize);

/// Outcome of looking up an interned [`ImportPrefixEntry`] by [`ImportPrefixIdx`].
enum ImportPrefixHit<'a> {
    /// Index out of bounds.
    Missing,
    /// Borrowed import prefix entry.
    Found(&'a ImportPrefixEntry),
}

/// Outcome of looking up a deduplicated [`ModulePrefixText`] by [`ModulePrefixId`].
enum ModulePrefixHit<'a> {
    /// Index out of bounds.
    Missing,
    /// Borrowed module prefix text.
    Found(&'a ModulePrefixText),
}

/// Look up an import prefix entry by [`ImportPrefixIdx`] without lossy fallbacks.
#[inline]
fn get_import_prefix(
    import_prefixes: &[ImportPrefixEntry],
    idx: ImportPrefixIdx,
) -> ImportPrefixHit<'_> {
    let Ok(pos) = usize::try_from(idx.0) else {
        return ImportPrefixHit::Missing;
    };
    match import_prefixes.get(pos) {
        Some(entry) => ImportPrefixHit::Found(entry),
        None => ImportPrefixHit::Missing,
    }
}

/// Look up a shared module prefix string by [`ModulePrefixId`] without lossy fallbacks.
#[inline]
fn get_module_prefix(
    module_prefixes: &[ModulePrefixText],
    id: ModulePrefixId,
) -> ModulePrefixHit<'_> {
    let Ok(pos) = usize::try_from(id.0) else {
        return ModulePrefixHit::Missing;
    };
    match module_prefixes.get(pos) {
        Some(text) => ModulePrefixHit::Found(text),
        None => ModulePrefixHit::Missing,
    }
}

/// Check whether `prefix` resolves to a live import or builtin entry without allocating.
pub(super) fn has_valid_prefix(
    prefix: QualPrefix,
    module_prefixes: &[ModulePrefixText],
    import_prefixes: &[ImportPrefixEntry],
) -> Flag {
    match prefix.decode() {
        QualPrefixKind::None => Flag::Lowered,
        QualPrefixKind::Builtin => Flag::Raised,
        QualPrefixKind::Import(idx) => {
            let ImportPrefixHit::Found(entry) = get_import_prefix(import_prefixes, idx) else {
                return Flag::Lowered;
            };
            let mod_id = match entry {
                ImportPrefixEntry::Module(id)
                | ImportPrefixEntry::FromMember { module: id, .. } => *id,
            };
            match get_module_prefix(module_prefixes, mod_id) {
                ModulePrefixHit::Found(_) => Flag::Raised,
                ModulePrefixHit::Missing => Flag::Lowered,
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
    tail: TailText<'_>,
    module_prefixes: &[ModulePrefixText],
    import_prefixes: &[ImportPrefixEntry],
    out: &mut RenderBuf,
) -> Result<Flag, WalkError> {
    let tail_str = tail.0;
    match prefix.decode() {
        QualPrefixKind::None => {
            out.0.extend_from_slice(tail_str.as_bytes());
            Ok(Flag::Raised)
        }
        QualPrefixKind::Builtin => {
            out.0
                .reserve(BUILTIN_MODULE.len() + 1_usize + tail_str.len());
            out.0.extend_from_slice(BUILTIN_MODULE.as_bytes());
            if !tail_str.is_empty() {
                out.0.push(b'.');
                out.0.extend_from_slice(tail_str.as_bytes());
            }
            Ok(Flag::Raised)
        }
        QualPrefixKind::Import(idx) => {
            let ImportPrefixHit::Found(entry) = get_import_prefix(import_prefixes, idx) else {
                return Err(WalkError::Library);
            };
            match entry {
                ImportPrefixEntry::Module(mod_id) => {
                    let ModulePrefixHit::Found(base) = get_module_prefix(module_prefixes, *mod_id)
                    else {
                        return Err(WalkError::Library);
                    };
                    out.0
                        .reserve(base.0.len() + usize::from(!tail_str.is_empty()) + tail_str.len());
                    out.0.extend_from_slice(base.0.as_bytes());
                    if !tail_str.is_empty() {
                        out.0.push(b'.');
                        out.0.extend_from_slice(tail_str.as_bytes());
                    }
                    Ok(Flag::Raised)
                }
                ImportPrefixEntry::FromMember { module, member } => {
                    let ModulePrefixHit::Found(base) = get_module_prefix(module_prefixes, *module)
                    else {
                        return Err(WalkError::Library);
                    };
                    out.0.reserve(
                        base.0.len()
                            + 1_usize
                            + member.0.len()
                            + usize::from(!tail_str.is_empty())
                            + tail_str.len(),
                    );
                    out.0.extend_from_slice(base.0.as_bytes());
                    out.0.push(b'.');
                    out.0.extend_from_slice(member.0.as_bytes());
                    if !tail_str.is_empty() {
                        out.0.push(b'.');
                        out.0.extend_from_slice(tail_str.as_bytes());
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
    tail: TailText<'_>,
    module_prefixes: &[ModulePrefixText],
    import_prefixes: &[ImportPrefixEntry],
) -> Result<SyntaxValue, WalkError> {
    let tail_str = tail.0;
    match prefix.decode() {
        QualPrefixKind::None => Ok(SyntaxValue::Text(tail_str.into())),
        QualPrefixKind::Builtin => {
            let mut out =
                CompactString::with_capacity(BUILTIN_MODULE.len() + 1_usize + tail_str.len());
            out.push_str(BUILTIN_MODULE);
            if !tail_str.is_empty() {
                out.push('.');
                out.push_str(tail_str);
            }
            Ok(SyntaxValue::Text(out.as_str().into()))
        }
        QualPrefixKind::Import(idx) => {
            let ImportPrefixHit::Found(entry) = get_import_prefix(import_prefixes, idx) else {
                return Err(WalkError::Library);
            };
            match entry {
                ImportPrefixEntry::Module(mod_id) => {
                    let ModulePrefixHit::Found(base) = get_module_prefix(module_prefixes, *mod_id)
                    else {
                        return Err(WalkError::Library);
                    };
                    if tail_str.is_empty() {
                        return Ok(SyntaxValue::Text(base.0.as_ref().into()));
                    }
                    let mut out =
                        CompactString::with_capacity(base.0.len() + 1_usize + tail_str.len());
                    out.push_str(base.0.as_ref());
                    out.push('.');
                    out.push_str(tail_str);
                    Ok(SyntaxValue::Text(out.as_str().into()))
                }
                ImportPrefixEntry::FromMember { module, member } => {
                    let ModulePrefixHit::Found(base) = get_module_prefix(module_prefixes, *module)
                    else {
                        return Err(WalkError::Library);
                    };
                    let extra = if tail_str.is_empty() {
                        0_usize
                    } else {
                        1_usize + tail_str.len()
                    };
                    let mut out = CompactString::with_capacity(
                        base.0.len() + 1_usize + member.0.len() + extra,
                    );
                    out.push_str(base.0.as_ref());
                    out.push('.');
                    out.push_str(member.0.as_str());
                    if !tail_str.is_empty() {
                        out.push('.');
                        out.push_str(tail_str);
                    }
                    Ok(SyntaxValue::Text(out.as_str().into()))
                }
            }
        }
    }
}

/// Format a resolved `QualPrefix` + root name + attribute segments into a dotted `QualifiedText`.
fn format_chain_with_prefix(
    prefix: QualPrefix,
    head_name: IdentSlice<'_>,
    attrs: &[IdentSlice<'_>],
    module_prefixes: &[ModulePrefixText],
    import_prefixes: &[ImportPrefixEntry],
) -> QualMatch {
    match prefix.decode() {
        QualPrefixKind::None => QualMatch::Absent,
        QualPrefixKind::Builtin => {
            let len = BUILTIN_MODULE.len()
                + 1_usize
                + head_name.0.len()
                + attrs
                    .iter()
                    .map(|part| part.0.len() + 1_usize)
                    .sum::<usize>();
            let mut out = CompactString::with_capacity(len);
            out.push_str(BUILTIN_MODULE);
            out.push('.');
            out.push_str(head_name.0);
            for part in attrs {
                out.push('.');
                out.push_str(part.0);
            }
            QualMatch::Found(QualifiedText(out))
        }
        QualPrefixKind::Import(idx) => {
            let ImportPrefixHit::Found(entry) = get_import_prefix(import_prefixes, idx) else {
                return QualMatch::Absent;
            };
            match entry {
                ImportPrefixEntry::Module(mod_id) => {
                    let ModulePrefixHit::Found(base) = get_module_prefix(module_prefixes, *mod_id)
                    else {
                        return QualMatch::Absent;
                    };
                    let len = base.0.len()
                        + attrs
                            .iter()
                            .map(|part| part.0.len() + 1_usize)
                            .sum::<usize>();
                    let mut out = CompactString::with_capacity(len);
                    out.push_str(base.0.as_ref());
                    for part in attrs {
                        out.push('.');
                        out.push_str(part.0);
                    }
                    QualMatch::Found(QualifiedText(out))
                }
                ImportPrefixEntry::FromMember { module, member } => {
                    let ModulePrefixHit::Found(base) = get_module_prefix(module_prefixes, *module)
                    else {
                        return QualMatch::Absent;
                    };
                    let len = base.0.len()
                        + 1_usize
                        + member.0.len()
                        + attrs
                            .iter()
                            .map(|part| part.0.len() + 1_usize)
                            .sum::<usize>();
                    let mut out = CompactString::with_capacity(len);
                    out.push_str(base.0.as_ref());
                    out.push('.');
                    out.push_str(member.0.as_str());
                    for part in attrs {
                        out.push('.');
                        out.push_str(part.0);
                    }
                    QualMatch::Found(QualifiedText(out))
                }
            }
        }
    }
}

/// Compute two bit positions in a 256-bit bloom filter for an identifier name.
#[inline]
fn bloom_bits(name: IdentSlice<'_>) -> BloomBits {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in name.0.as_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let hash2 = hash.rotate_right(17).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let bit1 = usize::from(hash.to_le_bytes()[0]);
    let bit2 = usize::from(hash2.to_le_bytes()[0]);
    BloomBits {
        w1: BloomWordIdx(bit1 >> 6),
        m1: BloomMask(1_u64 << (bit1 & 63)),
        w2: BloomWordIdx(bit2 >> 6),
        m2: BloomMask(1_u64 << (bit2 & 63)),
    }
}

/// Insert an identifier name into the 256-bit qualified-name head bloom filter.
#[inline]
pub(super) fn bloom_insert(bloom: &mut QualHeadBloom, name: IdentSlice<'_>) {
    let bits = bloom_bits(name);
    if let Some(slot) = bloom.0.get_mut(bits.w1.0) {
        *slot |= bits.m1.0;
    }
    if let Some(slot) = bloom.0.get_mut(bits.w2.0) {
        *slot |= bits.m2.0;
    }
}

/// Test whether `name` may have a non-empty `QualPrefix` in this module.
#[inline]
fn bloom_may_contain(bloom: &QualHeadBloom, name: IdentSlice<'_>) -> Flag {
    let bits = bloom_bits(name);
    let hit1 = bloom
        .0
        .get(bits.w1.0)
        .is_some_and(|word| (*word & bits.m1.0) != 0);
    let hit2 = bloom
        .0
        .get(bits.w2.0)
        .is_some_and(|word| (*word & bits.m2.0) != 0);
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
    attrs_stack: [IdentSlice<'ast>; 8],
    /// Count of valid segments in `attrs_stack` when `attrs_overflow` is empty.
    attrs_len: AttrCount,
    /// Heap buffer when attribute depth exceeds 8.
    attrs_overflow: Vec<IdentSlice<'ast>>,
}

impl<'ast> QualChainParts<'ast> {
    /// Borrow the attribute segments in source order.
    fn attrs(&self) -> &[IdentSlice<'ast>] {
        if self.attrs_overflow.is_empty() {
            match self.attrs_stack.get(..self.attrs_len.0) {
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

/// Outcome of decomposing an AST node into a loadable [`QualChainParts`].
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
            attrs_stack: [IdentSlice(EMPTY_STR); 8],
            attrs_len: AttrCount(0_usize),
            attrs_overflow: Vec::new(),
        });
    }
    if let AnyNodeRef::ExprAttribute(attr) = ast {
        if !matches!(attr.ctx, ExprContext::Load) {
            return ChainDecompose::Absent;
        }
        let mut stack = [IdentSlice(EMPTY_STR); 8];
        let mut len = 1_usize;
        if let Some(first) = stack.first_mut() {
            *first = IdentSlice(attr.attr.as_str());
        }
        let mut cur: &Expr = attr.value.as_ref();
        while let Expr::Attribute(inner) = cur {
            if let Some(slot) = stack.get_mut(len) {
                *slot = IdentSlice(inner.attr.as_str());
                len += 1;
                cur = inner.value.as_ref();
            } else {
                break;
            }
        }
        let mut overflow: Vec<IdentSlice<'_>> = if matches!(cur, Expr::Attribute(_)) {
            let mut vec = Vec::with_capacity(16);
            vec.extend_from_slice(&stack);
            while let Expr::Attribute(inner) = cur {
                vec.push(IdentSlice(inner.attr.as_str()));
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
            attrs_len: AttrCount(len),
            attrs_overflow: overflow,
        });
    }
    ChainDecompose::Absent
}

/// Head segments to join with trailing attributes when formatting a qualified name into scratch.
enum DottedHead<'a> {
    /// One prefix segment (`module`).
    Single(IdentSlice<'a>),
    /// Two prefix segments (`module.member` or `builtins.name`).
    Pair(IdentSlice<'a>, IdentSlice<'a>),
}

/// Read-only semantic tables needed to resolve qualified names without closures.
pub(super) struct QualLookupTables<'a> {
    /// Finalized binding occurrence map for head `ExprName` lookup.
    pub(super) occurrences: &'a FxHashMap<SemanticTarget, FinalOcc>,
    /// Deduplicated module-prefix strings.
    pub(super) module_prefixes: &'a [ModulePrefixText],
    /// Interned import prefixes.
    pub(super) import_prefixes: &'a [ImportPrefixEntry],
    /// 256-bit bloom filter of identifier heads that resolved to an import or builtin.
    pub(super) qual_head_bloom: &'a QualHeadBloom,
}

/// Resolve `SyntaxProperty::QualifiedName` into a borrowed UTF-8 byte slice using `scratch` when formatting dots.
pub(super) fn resolve_ast_qualified_bytes<'a>(
    ast: AnyNodeRef<'_>,
    origin: AnnotationOrigin,
    tables: &QualLookupTables<'a>,
    scratch: &'a mut TextScratch,
) -> FactBytesSlice<'a> {
    let ChainDecompose::Found(parts) = decompose_chain(ast) else {
        return FactBytesSlice::Absent;
    };
    let head_ident = IdentSlice(parts.head.id.as_str());
    if bloom_may_contain(tables.qual_head_bloom, head_ident) == Flag::Lowered {
        return FactBytesSlice::Absent;
    }
    let head_key = SemanticTarget {
        span: ScopedSpan {
            origin: PackedOrigin::from(origin),
            span: SpanKey::from(parts.head.range()),
        },
        kind: RuffNodeKind::ExprName,
    };
    let prefix = match tables.occurrences.get(&head_key) {
        Some(occ) => occ.qual_prefix,
        None => QualPrefix::NONE,
    };
    let attrs = parts.attrs();
    let head_join = match prefix.decode() {
        QualPrefixKind::None => return FactBytesSlice::Absent,
        QualPrefixKind::Import(idx) => {
            let ImportPrefixHit::Found(entry) = get_import_prefix(tables.import_prefixes, idx)
            else {
                return FactBytesSlice::Absent;
            };
            match entry {
                ImportPrefixEntry::Module(mod_id) => {
                    let ModulePrefixHit::Found(base) =
                        get_module_prefix(tables.module_prefixes, *mod_id)
                    else {
                        return FactBytesSlice::Absent;
                    };
                    DottedHead::Single(IdentSlice(base.0.as_ref()))
                }
                ImportPrefixEntry::FromMember { module, member } => {
                    let ModulePrefixHit::Found(base) =
                        get_module_prefix(tables.module_prefixes, *module)
                    else {
                        return FactBytesSlice::Absent;
                    };
                    DottedHead::Pair(IdentSlice(base.0.as_ref()), IdentSlice(member.0.as_str()))
                }
            }
        }
        QualPrefixKind::Builtin => DottedHead::Pair(IdentSlice(BUILTIN_MODULE), head_ident),
    };
    scratch.0.clear();
    match head_join {
        DottedHead::Single(first) => scratch.0.push_str(first.0),
        DottedHead::Pair(first, second) => {
            scratch.0.push_str(first.0);
            scratch.0.push('.');
            scratch.0.push_str(second.0);
        }
    }
    for part in attrs {
        scratch.0.push('.');
        scratch.0.push_str(part.0);
    }
    FactBytesSlice::Found(ByteSlice::from(scratch.0.as_bytes()))
}

/// Resolve `SyntaxProperty::QualifiedName` lazily from an `ExprName` or `ExprAttribute` AST node.
pub(super) fn resolve_ast_qualified(
    ast: AnyNodeRef<'_>,
    origin: AnnotationOrigin,
    tables: &QualLookupTables<'_>,
) -> SyntaxValue {
    let ChainDecompose::Found(parts) = decompose_chain(ast) else {
        return SyntaxValue::Absent;
    };
    let head_ident = IdentSlice(parts.head.id.as_str());
    if bloom_may_contain(tables.qual_head_bloom, head_ident) == Flag::Lowered {
        return SyntaxValue::Absent;
    }
    let head_key = SemanticTarget {
        span: ScopedSpan {
            origin: PackedOrigin::from(origin),
            span: SpanKey::from(parts.head.range()),
        },
        kind: RuffNodeKind::ExprName,
    };
    let prefix = match tables.occurrences.get(&head_key) {
        Some(occ) => occ.qual_prefix,
        None => QualPrefix::NONE,
    };
    if prefix == QualPrefix::NONE {
        return SyntaxValue::Absent;
    }
    let attrs = parts.attrs();
    match format_chain_with_prefix(
        prefix,
        head_ident,
        attrs,
        tables.module_prefixes,
        tables.import_prefixes,
    ) {
        QualMatch::Found(text) => SyntaxValue::Text(text.0.as_str().into()),
        QualMatch::Absent => SyntaxValue::Absent,
    }
}
