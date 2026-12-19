//! The projection of the adapter over a flat arena: `annotate`, `normalized`, `attach`, `jsx_names`, leaf insertion, and properties.
use super::super::constants::{NO_INDEX, SCRATCH_RETAIN_LIMIT};
use super::super::schemas;
use super::super::types::{
    ChildRange, DecodedIndex, DecoratorSplit, FlatArena, FlatNode, LiteralMatch, NodeIndex,
    OxcBuffers, OxcDecoded, PieceHandle, PieceRef, PropIndex, PropValue, RawLeaf,
    SemanticNodeIndex, TrackNodes,
};
use super::SyntaxOxcWriterReader;
use super::arena;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::SiblingHandle;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{FLOAT_NUMBER, INTEGER_NUMBER, NUMERIC_KIND, NUMERIC_VALUE};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use oxc_ast::AstKind;
use oxc_ast::ast::FormalParameter;
use oxc_parser::ParserReturn;
use oxc_semantic::{ReferenceId, Scoping};
use oxc_span::{GetSpan as _, Span};
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::decoded::types::FloatBits;

/// `ESTree` stores a binding's annotation inside the binding, including its range.
pub(in super::super) fn annotate(arena: &mut FlatArena, piece: NodeIndex) {
    let mut prev = PieceHandle(NO_INDEX);
    let mut cur =
        arena::node_at(arena, piece).map_or(PieceHandle(NO_INDEX), |node| node.first_child);
    let mut found = None;
    while let Some(target) = arena::piece_ref(cur) {
        let next = arena::next_sibling(arena, cur);
        if let PieceRef::Node(child_idx) = target
            && arena::node_at(arena, child_idx)
                .is_some_and(|child| child.kind == Kind::Node(Node::TSTypeAnnotation))
        {
            arena::unlink_child(arena, piece, prev, cur, next);
            found = Some(child_idx);
            break;
        }
        prev = cur;
        cur = next;
    }
    let Some(annotation) = found else {
        return;
    };
    let ann_end = arena::node_at(arena, annotation).map_or(0_u32, |node| node.span.end);
    let mut scan =
        arena::node_at(arena, piece).map_or(PieceHandle(NO_INDEX), |node| node.first_child);
    while let Some(target) = arena::piece_ref(scan) {
        if let PieceRef::Node(candidate) = target
            && arena::node_at(arena, candidate)
                .is_some_and(|child| child.kind != Kind::Node(Node::Decorator))
        {
            if let Some(binding) = arena::node_at_mut(arena, candidate) {
                binding.span.end = ann_end;
            }
            arena::append_child(arena, candidate, arena::node_handle(annotation));
            return;
        }
        scan = arena::next_sibling(arena, scan);
    }
}

/// JSX names have their own standard identity even where Oxc uses an identifier child.
pub(in super::super) fn jsx_names(
    arena: &mut FlatArena,
    _track_nodes: TrackNodes,
    piece: NodeIndex,
) {
    let mut cur =
        arena::node_at(arena, piece).map_or(PieceHandle(NO_INDEX), |node| node.first_child);
    while let Some(target) = arena::piece_ref(cur) {
        let next = arena::next_sibling(arena, cur);
        if let PieceRef::Node(child_idx) = target
            && let Some(child) = arena::node_at_mut(arena, child_idx)
            && child.kind == Kind::Node(Node::Identifier)
        {
            child.kind = Kind::Node(Node::JSXIdentifier);
        }
        cur = next;
    }
}

/// Splits `piece`'s children into decorator and non-decorator linked lists without allocation.
fn split_decorators(arena: &mut FlatArena, piece: NodeIndex) -> DecoratorSplit {
    let mut dec_first = PieceHandle(NO_INDEX);
    let mut dec_last = PieceHandle(NO_INDEX);
    let mut other_first = PieceHandle(NO_INDEX);
    let mut other_last = PieceHandle(NO_INDEX);
    let mut cur =
        arena::node_at(arena, piece).map_or(PieceHandle(NO_INDEX), |node| node.first_child);
    while let Some(target) = arena::piece_ref(cur) {
        let next = arena::next_sibling(arena, cur);
        arena::set_next_sibling(arena, cur, PieceHandle(NO_INDEX));
        let is_decorator = matches!(target, PieceRef::Node(child_idx) if arena::node_at(arena, child_idx)
            .is_some_and(|child| child.kind == Kind::Node(Node::Decorator)));
        if is_decorator {
            if dec_first.0 == NO_INDEX {
                dec_first = cur;
            } else {
                arena::set_next_sibling(arena, dec_last, cur);
            }
            dec_last = cur;
        } else {
            if other_first.0 == NO_INDEX {
                other_first = cur;
            } else {
                arena::set_next_sibling(arena, other_last, cur);
            }
            other_last = cur;
        }
        cur = next;
    }
    DecoratorSplit {
        decorators: ChildRange {
            first: dec_first,
            last: dec_last,
        },
        others: ChildRange {
            first: other_first,
            last: other_last,
        },
    }
}

/// Bind annotations, decorators and default values to the standard parameter node.
pub(in super::super) fn parameter(
    arena: &mut FlatArena,
    track_nodes: TrackNodes,
    piece: NodeIndex,
    parameter: &FormalParameter<'_>,
) {
    annotate(arena, piece);
    let split = split_decorators(arena, piece);
    if let Some(node) = arena::node_at_mut(arena, piece) {
        node.first_child = split.others.first;
        node.last_child = split.others.last;
    }
    if parameter.optional
        && parameter.type_annotation.is_none()
        && let Some(PieceRef::Node(binding_idx)) = arena::piece_ref(split.others.first)
        && let Some(binding) = arena::node_at_mut(arena, binding_idx)
    {
        binding.span.end = parameter
            .initializer
            .as_ref()
            .map_or(parameter.span.end, |_| parameter.pattern.span().end + 1_u32);
    }
    let property = parameter.accessibility.is_some() || parameter.readonly || parameter.r#override;
    let whole = arena::node_at(arena, piece).map_or(Span::new(0_u32, 0_u32), |node| node.span);
    if parameter.initializer.is_some()
        && let Some(node) = arena::node_at_mut(arena, piece)
    {
        node.kind = Kind::Node(Node::AssignmentPattern);
        node.span.start = parameter.pattern.span().start;
    }
    if property {
        let old = arena::node_at(arena, piece).copied();
        let old_sem_id = arena::semantic_id_of(arena, piece);
        if let Some(node) = arena::node_at_mut(arena, piece) {
            node.kind = Kind::Node(Node::TSParameterProperty);
            node.span = whole;
            node.first_child = PieceHandle(NO_INDEX);
            node.last_child = PieceHandle(NO_INDEX);
            node.first_prop = PropIndex(NO_INDEX);
        }
        arena::clear_semantic_id(arena, piece);
        if let Some(argument) = old {
            if matches!(argument.kind, Kind::Node(_)) {
                let arg_index = NodeIndex(u32::try_from(arena.nodes.len()).unwrap_or(NO_INDEX));
                arena.nodes.push(FlatNode {
                    next_sibling: PieceHandle(NO_INDEX),
                    ..argument
                });
                if track_nodes == TrackNodes::Yes {
                    let pushed = match old_sem_id {
                        Some(id) => id,
                        None => SemanticNodeIndex(NO_INDEX),
                    };
                    arena.node_ids.push(pushed);
                }
                arena::append_child(arena, piece, arena::node_handle(arg_index));
            } else {
                arena::splice_children(
                    arena,
                    piece,
                    ChildRange {
                        first: argument.first_child,
                        last: argument.last_child,
                    },
                );
            }
        }
        arena::splice_children(arena, piece, split.decorators);
    } else if parameter.initializer.is_some() {
        arena::splice_children(arena, piece, split.decorators);
    } else if let Some(PieceRef::Node(binding_idx)) = arena::piece_ref(split.others.first) {
        arena::splice_children(arena, binding_idx, split.decorators);
    } else {
        // A parameter with no binding child has no node to hold its decorators.
    }
}

/// Expression-bodied arrows omit the parser's block and expression-statement wrappers.
pub(in super::super) fn expression_body(
    arena: &mut FlatArena,
    _track_nodes: TrackNodes,
    piece: NodeIndex,
) {
    let mut prev = PieceHandle(NO_INDEX);
    let mut cur =
        arena::node_at(arena, piece).map_or(PieceHandle(NO_INDEX), |node| node.first_child);
    let mut found = None;
    while let Some(target) = arena::piece_ref(cur) {
        let next = arena::next_sibling(arena, cur);
        if let PieceRef::Node(child_idx) = target
            && arena::node_at(arena, child_idx)
                .is_some_and(|child| child.kind == Kind::Node(Node::BlockStatement))
        {
            arena::unlink_child(arena, piece, prev, cur, next);
            found = Some(child_idx);
            break;
        }
        prev = cur;
        cur = next;
    }
    let Some(block) = found else {
        return;
    };
    let mut stmt =
        arena::node_at(arena, block).map_or(PieceHandle(NO_INDEX), |node| node.first_child);
    while let Some(target) = arena::piece_ref(stmt) {
        let next_stmt = arena::next_sibling(arena, stmt);
        if let PieceRef::Node(stmt_idx) = target
            && let Some(children) = arena::node_at(arena, stmt_idx).map(|node| ChildRange {
                first: node.first_child,
                last: node.last_child,
            })
        {
            arena::splice_children(arena, piece, children);
        }
        stmt = next_stmt;
    }
}

/// Checks whether `node` has a direct `Literal` AST child with exact byte range `span`.
fn has_literal_child(arena: &FlatArena, node: NodeIndex, span: Span) -> LiteralMatch {
    let mut cur =
        arena::node_at(arena, node).map_or(PieceHandle(NO_INDEX), |entry| entry.first_child);
    while let Some(target) = arena::piece_ref(cur) {
        if let PieceRef::Node(child_idx) = target
            && arena::node_at(arena, child_idx)
                .is_some_and(|child| child.kind == Kind::Node(Node::Literal) && child.span == span)
        {
            return LiteralMatch::Present;
        }
        cur = arena::next_sibling(arena, cur);
    }
    LiteralMatch::Absent
}

/// Put a leaf under the first deepest AST node containing its range, using a monotonically
/// maintained ancestor `stack` so left-to-right leaf insertion runs in O(1) amortized time.
pub(in super::super) fn insert_leaf(
    arena: &mut FlatArena,
    cursors: &mut [SiblingHandle],
    stack: &mut Vec<SiblingHandle>,
    root: NodeIndex,
    mut raw: RawLeaf,
) {
    while stack.len() > 1_usize {
        let Some(&top_handle) = stack.last() else {
            break;
        };
        let top_idx = NodeIndex(top_handle.0);
        let keep = arena::node_at(arena, top_idx).is_some_and(|node| {
            node.span.start <= raw.span.start
                && node.span.end >= raw.span.end
                && !(raw.kind == Kind::Token(Token::String)
                    && node.kind == Kind::Node(Node::Literal))
        });
        if keep {
            break;
        }
        let _popped = stack.pop();
    }
    let mut current = stack.last().map_or(root, |handle| NodeIndex(handle.0));
    loop {
        let Some(node_kind) = arena::node_at(arena, current).map(|node| node.kind) else {
            return;
        };
        if node_kind == Kind::Node(Node::JSXAttribute)
            && raw.kind == Kind::Token(Token::String)
            && has_literal_child(arena, current, raw.span) == LiteralMatch::Present
        {
            raw.kind = Kind::Token(Token::JsxText);
        }
        let cursor_slot = usize::try_from(current.0).unwrap_or(usize::MAX);
        let mut cursor = cursors
            .get(cursor_slot)
            .map_or(PieceHandle(NO_INDEX), |handle| PieceHandle(handle.0));
        let mut descend = None;
        while let Some(target) = arena::piece_ref(cursor) {
            let child_idx = match target {
                PieceRef::Leaf(_) => {
                    cursor = arena::next_sibling(arena, cursor);
                    if let Some(slot) = cursors.get_mut(cursor_slot) {
                        *slot = SiblingHandle(cursor.0);
                    }
                    continue;
                }
                PieceRef::Node(index) => index,
            };
            let Some(child) = arena::node_at_mut(arena, child_idx) else {
                break;
            };
            if child.kind == Kind::Node(Node::TemplateElement)
                && raw.kind == Kind::Token(Token::Template)
                && raw.span.start <= child.span.start
                && child.span.end <= raw.span.end
            {
                child.span = raw.span;
            }
            let is_node = matches!(child.kind, Kind::Node(_));
            if is_node && child.span.start <= raw.span.start && child.span.end >= raw.span.end {
                descend = Some(child_idx);
                break;
            }
            if is_node && child.span.start > raw.span.start {
                break;
            }
            cursor = child.next_sibling;
            if let Some(slot) = cursors.get_mut(cursor_slot) {
                *slot = SiblingHandle(cursor.0);
            }
        }
        if let Some(child_idx) = descend {
            stack.push(SiblingHandle(child_idx.0));
            current = child_idx;
            continue;
        }
        if node_kind == Kind::Node(Node::JSXIdentifier)
            && matches!(raw.kind, Kind::Token(Token::Identifier | Token::Keyword))
        {
            raw.kind = Kind::Token(Token::JsxIdentifier);
        }
        if node_kind == Kind::Node(Node::Identifier)
            && raw.kind == Kind::Token(Token::Keyword)
            && raw.decoded.0 == NO_INDEX
        {
            raw.kind = Kind::Token(Token::Identifier);
        }
        let leaf_idx = arena::alloc_leaf(arena, raw);
        arena::append_child(arena, current, arena::leaf_handle(leaf_idx));
        return;
    }
}

/// The scalar properties the parser gives the node `kind`, returning the linked-list head in `arena.properties`.
pub(in super::super) fn node_properties(arena: &mut FlatArena, kind: AstKind<'_>) -> PropIndex {
    push_numeric_properties(arena, kind, PropIndex(NO_INDEX))
}

/// Where the name the reference `id` resolves to is first declared.
pub(in super::super) fn declaration_start(scoping: &Scoping, id: ReferenceId) -> Option<Offset> {
    scoping
        .get_reference(id)
        .symbol_id()
        .map(|symbol| Offset::from(scoping.symbol_span(symbol).start))
}

/// Preserve unlexed bytes as whitespace only when ECMAScript classifies them that way.
pub(in super::super) fn gap(
    arena: &mut FlatArena,
    cursors: &mut [SiblingHandle],
    stack: &mut Vec<SiblingHandle>,
    root: NodeIndex,
    text: NameText<'_>,
    start: Offset,
    end: Offset,
) {
    let (text, start, end) = (<&str>::from(text), u32::from(start), u32::from(end));
    let Some(source) = text.get(
        usize::try_from(start).unwrap_or(usize::MAX)..usize::try_from(end).unwrap_or(usize::MAX),
    ) else {
        return;
    };
    if !source.is_empty()
        && source
            .as_bytes()
            .iter()
            .all(|byte| matches!(*byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0B_u8 | 0x0C_u8))
    {
        insert_leaf(
            arena,
            cursors,
            stack,
            root,
            RawLeaf {
                kind: Kind::Extra(Extra::Whitespace),
                span: Span::new(start, end),
                decoded: DecodedIndex(NO_INDEX),
            },
        );
        return;
    }
    let mut from = start;
    let mut previous = None;
    for (index, character) in source.char_indices() {
        let kind = if character.is_whitespace() || character == '\u{feff}' {
            Extra::Whitespace
        } else {
            Extra::Error
        };
        let at = start + u32::try_from(index).unwrap_or(u32::MAX);
        if let Some(before) = previous
            && before != kind
        {
            insert_leaf(
                arena,
                cursors,
                stack,
                root,
                RawLeaf {
                    kind: Kind::Extra(before),
                    span: Span::new(from, at),
                    decoded: DecodedIndex(NO_INDEX),
                },
            );
            from = at;
        }
        previous = Some(kind);
    }
    if let Some(kind) = previous {
        insert_leaf(
            arena,
            cursors,
            stack,
            root,
            RawLeaf {
                kind: Kind::Extra(kind),
                span: Span::new(from, end),
                decoded: DecodedIndex(NO_INDEX),
            },
        );
    }
}

/// The numeric kind and value the parser decoded for a numeric literal, stored without parser-arena borrows.
fn push_numeric_properties(
    arena: &mut FlatArena,
    kind: AstKind<'_>,
    mut head: PropIndex,
) -> PropIndex {
    if let AstKind::NumericLiteral(literal) = kind {
        head = arena::push_prop(
            arena,
            head,
            NUMERIC_VALUE,
            PropValue::Float(FloatBits::from(literal.value.to_bits())),
        );
        head = arena::push_prop(
            arena,
            head,
            NUMERIC_KIND,
            PropValue::Static(NameText::from(FLOAT_NUMBER)),
        );
    } else if let AstKind::BigIntLiteral(literal) = kind {
        let range = arena::intern_text(arena, NameText::from(literal.value.as_str()));
        head = arena::push_prop(arena, head, NUMERIC_VALUE, PropValue::Pooled(range));
        head = arena::push_prop(
            arena,
            head,
            NUMERIC_KIND,
            PropValue::Static(NameText::from(INTEGER_NUMBER)),
        );
    } else {
        // Non-numeric nodes carry no numeric properties.
    }
    head
}

/// Attach tokens, comments, hashbang and gaps in source order.
pub(in super::super) trait LeafProjectionServicePort {
    /// Collects lexed tokens, hashbang, and comments from `parsed` into sorted `RawLeaf` entries.
    fn collect_raw_leaves(
        &mut self,
        parsed: &ParserReturn<'_>,
        decoded: &[OxcDecoded],
        leaves: &mut Vec<RawLeaf>,
    );
    /// Merge the gathered tokens into the numbered projection.
    fn attach_leaves(
        &mut self,
        parsed: &ParserReturn<'_>,
        source: NameText<'_>,
        length: Offset,
        root: NodeIndex,
        buffers: &mut OxcBuffers,
    );
}
/// Builds a `RawLeaf` for one Oxc comment token.
#[inline]
fn comment_leaf(comment: &oxc_ast::Comment) -> RawLeaf {
    RawLeaf {
        kind: Kind::Token(if comment.is_line() {
            Token::Line
        } else {
            Token::Block
        }),
        span: comment.span,
        decoded: DecodedIndex(NO_INDEX),
    }
}

/// Looks up the decoded entry matching `span` using a two-pointer cursor when tokens are non-decreasing,
/// falling back to binary search on out-of-order spans.
#[inline]
fn find_decoded_entry<'d>(
    decoded: &'d [OxcDecoded],
    span: Span,
    dec_idx: &mut usize,
    prev_key: &mut (u32, u32),
) -> Option<&'d OxcDecoded> {
    if decoded.is_empty() {
        return None;
    }
    let key = (span.start, span.end);
    let found = if key >= *prev_key {
        while let Some(entry) = decoded.get(*dec_idx) {
            if (entry.span.start, entry.span.end) < key {
                *dec_idx += 1_usize;
            } else {
                break;
            }
        }
        decoded
            .get(*dec_idx)
            .filter(|entry| (entry.span.start, entry.span.end) == key)
    } else {
        match decoded.binary_search_by_key(&key, |entry| (entry.span.start, entry.span.end)) {
            Ok(index) => decoded.get(index),
            Err(_) => None,
        }
    };
    *prev_key = key;
    found
}

impl<I: Instruments, T, R, Tree: TreeRead, D> LeafProjectionServicePort
    for SyntaxOxcWriterReader<'_, I, T, R, D, Tree>
{
    /// Collects lexed tokens, hashbang, and comments from `parsed` into sorted `RawLeaf` entries.
    fn collect_raw_leaves(
        &mut self,
        parsed: &ParserReturn<'_>,
        decoded: &[OxcDecoded],
        leaves: &mut Vec<RawLeaf>,
    ) {
        leaves.clear();
        let needed = parsed.tokens.len()
            + parsed.program.comments.len()
            + usize::from(parsed.program.hashbang.is_some());
        if leaves.capacity() < needed {
            leaves.reserve(needed);
        }
        let mut prev_leaf_start = 0_u32;
        let mut sorted = true;
        let mut push_leaf = |out: &mut Vec<RawLeaf>, raw: RawLeaf| {
            if !out.is_empty() && raw.span.start < prev_leaf_start {
                sorted = false;
            }
            prev_leaf_start = raw.span.start;
            out.push(raw);
        };
        if let Some(hashbang) = &parsed.program.hashbang {
            push_leaf(
                leaves,
                RawLeaf {
                    kind: Kind::Extra(Extra::Hashbang),
                    span: hashbang.span,
                    decoded: DecodedIndex(NO_INDEX),
                },
            );
        }
        let comments = &parsed.program.comments;
        let mut comment_idx = 0_usize;
        let mut dec_idx = 0_usize;
        let mut prev_token_key = (0_u32, 0_u32);
        for token in &parsed.tokens {
            if token.start() >= token.end() {
                continue;
            }
            let span = Span::new(token.start(), token.end());
            while let Some(comment) = comments.get(comment_idx) {
                if comment.span.start > span.start {
                    break;
                }
                push_leaf(leaves, comment_leaf(comment));
                comment_idx += 1_usize;
            }
            let mapped = match schemas::token_kind(token.kind()) {
                Ok(tok) => Kind::Token(tok),
                Err(unrecognized) => {
                    let message = format!("unrecognized parser token: {unrecognized:?}");
                    self.diagnose(
                        NameText::from(message.as_str()),
                        Offset::from(span.start),
                        Offset::from(span.end),
                    );
                    Kind::Extra(Extra::Error)
                }
            };
            let mut raw = RawLeaf {
                kind: mapped,
                span,
                decoded: DecodedIndex(NO_INDEX),
            };
            if let Some(entry) =
                find_decoded_entry(decoded, span, &mut dec_idx, &mut prev_token_key)
            {
                raw.kind = Kind::Token(entry.token_kind);
                raw.decoded = entry.range;
            }
            push_leaf(leaves, raw);
        }
        if let Some(remaining) = comments.get(comment_idx..) {
            for comment in remaining {
                push_leaf(leaves, comment_leaf(comment));
            }
        }
        if !sorted {
            leaves.sort_unstable_by_key(|leaf| leaf.span.start);
        }
    }
    /// Merge the gathered tokens into the numbered projection.
    fn attach_leaves(
        &mut self,
        parsed: &ParserReturn<'_>,
        source: NameText<'_>,
        length: Offset,
        root: NodeIndex,
        buffers: &mut OxcBuffers,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxOxcWriterReader.attach_leaves)
        )));

        self.collect_raw_leaves(parsed, &buffers.decoded, &mut buffers.raw_leaves);
        let arena = &mut buffers.arena;
        let (cursors, stack) = self.leaf_scratches();
        cursors.clear();
        cursors.extend(
            arena
                .nodes
                .iter()
                .map(|node| SiblingHandle(node.first_child.0)),
        );
        stack.clear();
        stack.push(SiblingHandle(root.0));
        let needed_leaves = buffers.raw_leaves.len().saturating_mul(2_usize);
        if arena.leaves.capacity() < needed_leaves {
            arena.leaves.reserve(needed_leaves);
        }
        let mut end = 0_u32;
        for &token in &buffers.raw_leaves {
            if token.span.start > end {
                gap(
                    arena,
                    cursors,
                    stack,
                    root,
                    source,
                    Offset::from(end),
                    Offset::from(token.span.start),
                );
            }
            end = token.span.end;
            insert_leaf(arena, cursors, stack, root, token);
        }
        let readable = u32::try_from(<&str>::from(source).len()).unwrap_or(u32::MAX);
        if end < readable {
            gap(
                arena,
                cursors,
                stack,
                root,
                source,
                Offset::from(end),
                Offset::from(readable),
            );
        }
        let length_bytes = u32::from(length);
        if readable < length_bytes {
            insert_leaf(
                arena,
                cursors,
                stack,
                root,
                RawLeaf {
                    kind: Kind::Extra(Extra::Error),
                    span: Span::new(readable, length_bytes),
                    decoded: DecodedIndex(NO_INDEX),
                },
            );
        }
        if cursors.capacity() > SCRATCH_RETAIN_LIMIT {
            *cursors = Vec::new();
        } else {
            cursors.clear();
        }
        if stack.capacity() > SCRATCH_RETAIN_LIMIT {
            *stack = Vec::new();
        } else {
            stack.clear();
        }

        self.instruments.leave(mark, &[]);
    }
}
