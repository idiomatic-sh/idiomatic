//! Pure stateless Rowan green-tree inspection helpers for Rust lexical binding resolution.

use super::super::constants::{
    BINDING_KIND_CONST, BINDING_KIND_FUNCTION, BINDING_KIND_IMPORT, BINDING_KIND_MODULE,
    BINDING_KIND_PARAMETER, BINDING_KIND_STATIC, BINDING_KIND_TYPE, BINDING_KIND_VARIABLE,
    RUST_BUILTIN_TYPES, SELF_SEGMENT,
};
use super::super::schemas;
use super::super::types::{GreenChild, GreenView, NameRefToken, RaBindingKind, ScopeDepth};
use crate::domain::syntax::types::LexemeText;
use ra_ap_syntax::{NodeOrToken, SyntaxKind};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::lexical_scope::schema::BuiltinStatus;
use ryo_language::{ByteSpan, Flag, NameText, Offset};

/// Direct children summary of one Rust `USE_TREE` node.
pub(super) struct UseTreeInfo<'ast> {
    /// Optional `as alias` or `as _` clause.
    pub rename: UseRename<'ast>,
    /// Last non-`self` path segment visible to this tree or its nested list.
    pub last_seg: FoundIdent<'ast>,
    /// Span of the final path segment (or the tree itself).
    pub last_span: ByteSpan,
    /// Whether this `USE_TREE` contains a glob `*` token.
    pub is_star: Flag,
    /// Nested `USE_TREE_LIST`, if present.
    pub list_node: FoundGreenSpan<'ast>,
}

/// Optional direct `NAME` child node and its identifier spelling.
pub(super) enum DirectName<'ast> {
    /// Node has no direct `NAME` child with an `IDENT` token.
    Absent,
    /// Matched `NAME` child spelling and byte span.
    Present {
        /// Identifier spelling.
        name: LexemeText<'ast>,
        /// Byte span of the `NAME` node.
        span: ByteSpan,
    },
}

/// Borrowed green node paired with its exact source byte span.
#[derive(Clone, Copy)]
pub(super) struct GreenSpan<'ast> {
    /// Borrowed child green node.
    pub green: GreenView<'ast>,
    /// Exact source byte span.
    pub span: ByteSpan,
}

/// Optional borrowed green child paired with its byte span.
#[derive(Clone, Copy)]
pub(super) enum FoundGreenSpan<'ast> {
    /// No matching child node seen yet.
    Absent,
    /// Matched child node and its exact byte span.
    Present(GreenSpan<'ast>),
}

/// Optional item binding kind mapped from a hoisted Rust item production.
#[derive(Clone, Copy)]
pub(super) enum HoistedItem {
    /// Child is not a directly hoisted named item.
    None,
    /// Child is a named item declaring a binding of this category.
    Named(RaBindingKind),
}

/// Optional borrowed identifier slice extracted from a Rust green node.
#[derive(Clone, Copy)]
pub(super) enum FoundIdent<'ast> {
    /// No identifier token present.
    Absent,
    /// Borrowed identifier text.
    Text(LexemeText<'ast>),
}

/// Extracted identifier or keyword segment inside a Rust `PATH`.
#[derive(Clone, Copy)]
pub(super) struct PathSeg<'ast> {
    /// Segment text spelling.
    pub name: LexemeText<'ast>,
    /// Exact byte span of the segment token.
    pub span: ByteSpan,
    /// Whether this segment can refer to a lexical binding (`IDENT`, `self`, `Self`).
    pub lexical: Flag,
}

/// Alias or discard target of a `RENAME` node (`as foo` vs `as _`).
#[derive(Clone, Copy)]
pub(super) enum UseRename<'ast> {
    /// No `as` rename clause present.
    None,
    /// Renamed to an explicit identifier (`as alias`) with its `NAME` span.
    Alias {
        /// Imported local name spelling.
        name: LexemeText<'ast>,
        /// Byte span of the alias `NAME` node.
        span: ByteSpan,
    },
    /// Anonymous trait-only import (`as _`) — introduces no lexical binding.
    Discard,
}

/// Leading segment extracted from a Rust `PATH` node.
pub(super) enum PathHead<'ast> {
    /// Path is empty or starts with `::`, `crate::`, `super::`, or `self::`.
    NonLexical,
    /// Single-segment lexical identifier (`x` or bare `self`).
    Single {
        /// Identifier text.
        name: LexemeText<'ast>,
    },
    /// Multi-segment path whose leading segment (`a` in `a::b`) is lexical.
    QualifiedHead {
        /// Leading segment identifier text.
        name: LexemeText<'ast>,
        /// Byte span of the leading `NAME_REF`.
        span: ByteSpan,
    },
}

/// Assignment classification of a Rust `BIN_EXPR`.
pub(super) enum AssignMode {
    /// Plain assignment (`=`).
    Write,
    /// Compound assignment (`+=`, `-=`, etc.).
    ReadWrite,
    /// Non-assignment binary operator (`+`, `==`, etc.).
    ReadOnly,
}

/// Whether a Rust `PATH` is relative, starts with `::`, or begins with a `<T as Trait>` anchor.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PathRoot {
    /// Path starts with an ordinary lexical or keyword segment.
    Relative,
    /// Path starts with a leading `::` root separator.
    Absolute,
    /// Path starts with a `<Type>` or `<Type as Trait>` type anchor.
    TypeAnchored,
}

/// Static binding category label for `RaBindingKind`.
pub(super) const fn binding_kind_label(kind: RaBindingKind) -> NameText<'static> {
    let text = match kind {
        RaBindingKind::Variable => BINDING_KIND_VARIABLE,
        RaBindingKind::Parameter => BINDING_KIND_PARAMETER,
        RaBindingKind::Function => BINDING_KIND_FUNCTION,
        RaBindingKind::Type => BINDING_KIND_TYPE,
        RaBindingKind::Const => BINDING_KIND_CONST,
        RaBindingKind::Static => BINDING_KIND_STATIC,
        RaBindingKind::Module => BINDING_KIND_MODULE,
        RaBindingKind::Import => BINDING_KIND_IMPORT,
    };
    NameText(text)
}

/// Classify whether `name` is a Rust built-in primitive type or `Self`.
pub(super) fn builtin_status(name: LexemeText<'_>) -> BuiltinStatus {
    if RUST_BUILTIN_TYPES.binary_search(&name.0).is_ok() {
        BuiltinStatus::Builtin
    } else {
        BuiltinStatus::User
    }
}

/// Whether `kind` is a Rust pattern production.
pub(super) const fn is_pat_kind(kind: SyntaxKind) -> Flag {
    if matches!(
        kind,
        SyntaxKind::IDENT_PAT
            | SyntaxKind::WILDCARD_PAT
            | SyntaxKind::TUPLE_PAT
            | SyntaxKind::SLICE_PAT
            | SyntaxKind::RECORD_PAT
            | SyntaxKind::TUPLE_STRUCT_PAT
            | SyntaxKind::OR_PAT
            | SyntaxKind::REF_PAT
            | SyntaxKind::BOX_PAT
            | SyntaxKind::PAREN_PAT
            | SyntaxKind::PATH_PAT
            | SyntaxKind::LITERAL_PAT
            | SyntaxKind::RANGE_PAT
            | SyntaxKind::REST_PAT
            | SyntaxKind::CONST_BLOCK_PAT
            | SyntaxKind::DEREF_PAT
            | SyntaxKind::MACRO_PAT
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `kind` is a compound or identifier pattern descended during binding.
pub(super) const fn is_binding_pat_kind(kind: SyntaxKind) -> Flag {
    if matches!(
        kind,
        SyntaxKind::IDENT_PAT
            | SyntaxKind::TUPLE_PAT
            | SyntaxKind::SLICE_PAT
            | SyntaxKind::RECORD_PAT
            | SyntaxKind::RECORD_PAT_FIELD_LIST
            | SyntaxKind::RECORD_PAT_FIELD
            | SyntaxKind::TUPLE_STRUCT_PAT
            | SyntaxKind::OR_PAT
            | SyntaxKind::REF_PAT
            | SyntaxKind::BOX_PAT
            | SyntaxKind::PAREN_PAT
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Map a direct child `SyntaxKind` to its hoisted item binding category, if any.
pub(super) const fn hoisted_item_kind(kind: SyntaxKind) -> HoistedItem {
    if matches!(kind, SyntaxKind::FN) {
        HoistedItem::Named(RaBindingKind::Function)
    } else if matches!(
        kind,
        SyntaxKind::STRUCT | SyntaxKind::ENUM | SyntaxKind::TRAIT | SyntaxKind::TYPE_ALIAS
    ) {
        HoistedItem::Named(RaBindingKind::Type)
    } else if matches!(kind, SyntaxKind::CONST) {
        HoistedItem::Named(RaBindingKind::Const)
    } else if matches!(kind, SyntaxKind::STATIC) {
        HoistedItem::Named(RaBindingKind::Static)
    } else if matches!(kind, SyntaxKind::MODULE) {
        HoistedItem::Named(RaBindingKind::Module)
    } else {
        HoistedItem::None
    }
}

/// Extract the first `IDENT` token directly inside a `NAME` node.
pub(super) fn name_node_ident(name: GreenView<'_>) -> FoundIdent<'_> {
    for tok in name.0.children() {
        if let NodeOrToken::Token(leaf) = tok
            && schemas::raw_kind(leaf.kind().0) == SyntaxKind::IDENT
        {
            return FoundIdent::Text(LexemeText(leaf.text()));
        }
    }
    FoundIdent::Absent
}

/// Locate the direct `NAME` child node and its identifier spelling inside `node`.
pub(super) fn direct_name_info(node: GreenView<'_>, start: Offset) -> DirectName<'_> {
    let mut cursor = u32::from(start);
    for child in node.0.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(sub) = child
            && schemas::raw_kind(sub.kind().0) == SyntaxKind::NAME
            && let FoundIdent::Text(name) = name_node_ident(GreenView(sub))
        {
            return DirectName::Present {
                name,
                span: ByteSpan {
                    start: Offset::from(cursor),
                    end: Offset::from(cursor.saturating_add(len)),
                },
            };
        }
        cursor = cursor.saturating_add(len);
    }
    DirectName::Absent
}

/// Classify a `BIN_EXPR`'s assignment mode from its direct operator token.
pub(super) fn bin_assign_mode(green: GreenView<'_>) -> AssignMode {
    for child in green.0.children() {
        if let NodeOrToken::Token(tok) = child {
            let kind = schemas::raw_kind(tok.kind().0);
            if kind == SyntaxKind::EQ {
                return AssignMode::Write;
            }
            if matches!(
                kind,
                SyntaxKind::PLUSEQ
                    | SyntaxKind::MINUSEQ
                    | SyntaxKind::STAREQ
                    | SyntaxKind::SLASHEQ
                    | SyntaxKind::PERCENTEQ
                    | SyntaxKind::AMPEQ
                    | SyntaxKind::PIPEEQ
                    | SyntaxKind::CARETEQ
                    | SyntaxKind::SHLEQ
                    | SyntaxKind::SHREQ
            ) {
                return AssignMode::ReadWrite;
            }
        }
    }
    AssignMode::ReadOnly
}

/// Whether `green` has a direct `COLON` token (`Foo { field: val }` vs shorthand `Foo { x }`).
pub(super) fn has_direct_colon(green: GreenView<'_>) -> Flag {
    for child in green.0.children() {
        if let NodeOrToken::Token(tok) = child
            && schemas::raw_kind(tok.kind().0) == SyntaxKind::COLON
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Whether `green` has a direct child production sharing its exact byte span `span`.
pub(super) fn has_same_span_child(green: GreenView<'_>, span: ByteSpan) -> Flag {
    let mut cursor = u32::from(span.start);
    for child in green.0.children() {
        let len = u32::from(child.text_len());
        if matches!(child, NodeOrToken::Node(_))
            && Offset::from(cursor) == span.start
            && Offset::from(cursor.saturating_add(len)) == span.end
        {
            return Flag::Raised;
        }
        cursor = cursor.saturating_add(len);
    }
    Flag::Lowered
}

/// Byte offset of the direct `ELSE_KW` token inside an `IF_EXPR`, or `u32::MAX` when absent.
pub(super) fn else_keyword_offset(green: GreenView<'_>, start: Offset) -> Offset {
    let mut cursor = u32::from(start);
    for part in green.0.children() {
        let len = u32::from(part.text_len());
        if let NodeOrToken::Token(tok) = part
            && schemas::raw_kind(tok.kind().0) == SyntaxKind::ELSE_KW
        {
            return Offset::from(cursor);
        }
        cursor = cursor.saturating_add(len);
    }
    Offset::from(u32::MAX)
}

/// Whether a single `IDENT_PAT` node names an identifier bound directly at `cur_depth`.
fn pat_ident_in_frame(
    node: GreenView<'_>,
    frame_depth: &FxHashMap<LexemeText<'_>, ScopeDepth>,
    cur_depth: ScopeDepth,
) -> Flag {
    if schemas::raw_kind(node.0.kind().0) == SyntaxKind::IDENT_PAT
        && let DirectName::Present { name, .. } = direct_name_info(node, Offset::from(0_u32))
        && frame_depth.get(&name).copied() == Some(cur_depth)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether any `IDENT_PAT` inside `pat` names an identifier already declared directly at `cur_depth`.
pub(super) fn pat_shadows_frame(
    pat: GreenView<'_>,
    frame_depth: &FxHashMap<LexemeText<'_>, ScopeDepth>,
    cur_depth: ScopeDepth,
) -> Flag {
    if pat_ident_in_frame(pat, frame_depth, cur_depth) == Flag::Raised {
        return Flag::Raised;
    }
    let mut stack = vec![schemas::green_children(pat)];
    while let Some(iter) = stack.last_mut() {
        let Some(child) = iter.next() else {
            drop(stack.pop());
            continue;
        };
        let GreenChild::Node { green, .. } = child else {
            continue;
        };
        if is_binding_pat_kind(schemas::raw_kind(green.0.kind().0)) == Flag::Lowered {
            continue;
        }
        if pat_ident_in_frame(green, frame_depth, cur_depth) == Flag::Raised {
            return Flag::Raised;
        }
        stack.push(schemas::green_children(green));
    }
    Flag::Lowered
}

/// Mutable collector for ordered `PathSeg` entries and path root kind from a `PATH` green node.
struct PathSegCollector<'ast, 'out> {
    /// Destination list of path segments in source order.
    out: &'out mut Vec<PathSeg<'ast>>,
    /// Root classification of the path (`Relative`, leading `::` `Absolute`, or `<T>` `TypeAnchored`).
    root: PathRoot,
}

impl<'ast> PathSegCollector<'ast, '_> {
    /// Push the identifier or keyword token from one `PATH_SEGMENT`.
    fn collect_segment_ident(&mut self, segment: GreenView<'ast>, start: Offset) {
        let mut cursor = u32::from(start);
        for part in segment.0.children() {
            let len = u32::from(part.text_len());
            match part {
                NodeOrToken::Token(tok) => {
                    let kind = schemas::raw_kind(tok.kind().0);
                    if kind == SyntaxKind::COLON2 {
                        self.root = PathRoot::Absolute;
                    } else if matches!(
                        kind,
                        SyntaxKind::SELF_KW | SyntaxKind::SUPER_KW | SyntaxKind::CRATE_KW
                    ) {
                        let lexical = if kind == SyntaxKind::SELF_KW {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        };
                        self.out.push(PathSeg {
                            name: LexemeText(tok.text()),
                            span: ByteSpan {
                                start: Offset::from(cursor),
                                end: Offset::from(cursor.saturating_add(len)),
                            },
                            lexical,
                        });
                    } else {
                        // Other tokens inside PATH_SEGMENT are non-segment punctuation/trivia.
                    }
                }
                NodeOrToken::Node(sub) => {
                    let sub_kind = schemas::raw_kind(sub.kind().0);
                    if sub_kind == SyntaxKind::NAME_REF {
                        if let NameRefToken::Found {
                            text,
                            kind,
                            offset,
                            len: leaf_len,
                        } = schemas::name_ref_token(GreenView(sub))
                        {
                            let lexical = if matches!(
                                kind,
                                SyntaxKind::IDENT | SyntaxKind::SELF_KW | SyntaxKind::SELF_TYPE_KW
                            ) {
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            };
                            let tok_start = cursor.saturating_add(u32::from(offset));
                            self.out.push(PathSeg {
                                name: text,
                                span: ByteSpan {
                                    start: Offset::from(tok_start),
                                    end: Offset::from(
                                        tok_start.saturating_add(u32::from(leaf_len)),
                                    ),
                                },
                                lexical,
                            });
                        }
                    } else if sub_kind == SyntaxKind::TYPE_ANCHOR {
                        self.root = PathRoot::TypeAnchored;
                    } else {
                        // Generic arg lists and other child nodes carry no segment identifier.
                    }
                }
            }
            cursor = cursor.saturating_add(len);
        }
    }
}

/// Collect ordered `PathSeg` entries from a Rust `PATH` green node without heap allocation.
pub(super) fn collect_path_segments<'ast>(
    path: GreenView<'ast>,
    start: Offset,
    out: &mut Vec<PathSeg<'ast>>,
) -> PathRoot {
    let base = out.len();
    let mut collector = PathSegCollector {
        out,
        root: PathRoot::Relative,
    };
    let mut iter = schemas::green_children(path);
    let mut cursor = u32::from(start);
    let mut next_path = FoundGreenSpan::Absent;
    let mut saw_child_node = Flag::Lowered;
    loop {
        let next_child = iter.next();
        match next_child {
            None => {
                let FoundGreenSpan::Present(parent_path) = next_path else {
                    break;
                };
                next_path = FoundGreenSpan::Absent;
                saw_child_node = Flag::Lowered;
                iter = schemas::green_children(parent_path.green);
                cursor = u32::from(parent_path.span.start);
            }
            Some(GreenChild::Token { kind, len, .. }) => {
                if saw_child_node == Flag::Lowered && kind == SyntaxKind::COLON2 {
                    collector.root = PathRoot::Absolute;
                }
                cursor = cursor.saturating_add(u32::from(len));
            }
            Some(GreenChild::Node { green, len }) => {
                let child_start = Offset::from(cursor);
                cursor = cursor.saturating_add(u32::from(len));
                let kind = schemas::raw_kind(green.0.kind().0);
                if kind == SyntaxKind::PATH {
                    saw_child_node = Flag::Raised;
                    next_path = FoundGreenSpan::Present(GreenSpan {
                        green,
                        span: ByteSpan {
                            start: child_start,
                            end: Offset::from(cursor),
                        },
                    });
                } else if kind == SyntaxKind::PATH_SEGMENT {
                    saw_child_node = Flag::Raised;
                    collector.collect_segment_ident(green, child_start);
                } else if kind == SyntaxKind::TYPE_ANCHOR {
                    saw_child_node = Flag::Raised;
                    collector.root = PathRoot::TypeAnchored;
                } else {
                    // Other children are not path segments.
                }
            }
        }
    }
    if let Some(added) = collector.out.get_mut(base..) {
        added.reverse();
    }
    collector.root
}

/// Extract the leading lexical identifier from a `PATH` green node.
pub(super) fn path_head(path: GreenView<'_>, start: Offset) -> PathHead<'_> {
    let mut segs = Vec::new();
    if collect_path_segments(path, start, &mut segs) != PathRoot::Relative {
        return PathHead::NonLexical;
    }
    let Some(&first) = segs.first() else {
        return PathHead::NonLexical;
    };
    if first.lexical == Flag::Lowered {
        return PathHead::NonLexical;
    }
    if segs.len() == 1_usize {
        PathHead::Single { name: first.name }
    } else if first.name.0 == SELF_SEGMENT {
        PathHead::NonLexical
    } else {
        PathHead::QualifiedHead {
            name: first.name,
            span: first.span,
        }
    }
}

/// Parse a `RENAME` child inside a `USE_TREE`.
pub(super) fn parse_use_rename(node: GreenView<'_>, start: Offset) -> UseRename<'_> {
    let mut cursor = u32::from(start);
    for part in node.0.children() {
        let len = u32::from(part.text_len());
        match part {
            NodeOrToken::Token(tok)
                if schemas::raw_kind(tok.kind().0) == SyntaxKind::UNDERSCORE =>
            {
                return UseRename::Discard;
            }
            NodeOrToken::Node(sub) if schemas::raw_kind(sub.kind().0) == SyntaxKind::NAME => {
                if let FoundIdent::Text(ident) = name_node_ident(GreenView(sub)) {
                    return UseRename::Alias {
                        name: ident,
                        span: ByteSpan {
                            start: Offset::from(cursor),
                            end: Offset::from(cursor.saturating_add(len)),
                        },
                    };
                }
            }
            NodeOrToken::Token(_) | NodeOrToken::Node(_) => {}
        }
        cursor = cursor.saturating_add(len);
    }
    UseRename::None
}

/// Inspect the direct children of a `USE_TREE` in one pass, reusing `segs`.
pub(super) fn inspect_use_tree<'ast>(
    tree: GreenSpan<'ast>,
    parent_last: FoundIdent<'ast>,
    segs: &mut Vec<PathSeg<'ast>>,
) -> UseTreeInfo<'ast> {
    let mut rename = UseRename::None;
    let mut last_seg = parent_last;
    let mut last_span = tree.span;
    let mut is_star = Flag::Lowered;
    let mut list_node = FoundGreenSpan::Absent;
    let mut cursor = u32::from(tree.span.start);

    for child in schemas::green_children(tree.green) {
        let len = schemas::green_child_len(child);
        let start = Offset::from(cursor);
        cursor = cursor.saturating_add(u32::from(len));
        match child {
            GreenChild::Token {
                kind: SyntaxKind::STAR,
                ..
            } => is_star = Flag::Raised,
            GreenChild::Token { .. } => {}
            GreenChild::Node { green, .. } => {
                let kind = schemas::raw_kind(green.0.kind().0);
                if kind == SyntaxKind::PATH {
                    segs.clear();
                    match collect_path_segments(green, start, segs) {
                        PathRoot::Relative | PathRoot::Absolute | PathRoot::TypeAnchored => {}
                    }
                    if let Some(&seg) = segs.last() {
                        if seg.name.0 != SELF_SEGMENT {
                            last_seg = FoundIdent::Text(seg.name);
                        }
                        last_span = seg.span;
                    }
                } else if kind == SyntaxKind::RENAME {
                    rename = parse_use_rename(green, start);
                } else if kind == SyntaxKind::USE_TREE_LIST {
                    list_node = FoundGreenSpan::Present(GreenSpan {
                        green,
                        span: ByteSpan {
                            start,
                            end: Offset::from(cursor),
                        },
                    });
                } else {
                    // Other USE_TREE children introduce no bindings.
                }
            }
        }
    }
    UseTreeInfo {
        rename,
        last_seg,
        last_span,
        is_star,
        list_node,
    }
}
