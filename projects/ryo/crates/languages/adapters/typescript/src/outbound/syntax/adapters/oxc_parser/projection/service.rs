//! The projection of the adapter over a flat arena: `annotate`, `normalized`, `attach`, `jsx_names`, leaf insertion, and properties.

use super::super::arena::service::{
    alloc_leaf, alloc_node, append_child, clear_semantic_id, intern_text, leaf_handle,
    next_sibling, node_at, node_at_mut, node_handle, piece_ref, push_decoded, push_prop,
    semantic_id_of, set_next_sibling, span_of, splice_children, unlink_child,
};
use super::super::constants::NO_INDEX;
use super::super::types::{
    ChildRange, DecodedIndex, DecoratorSplit, FlatArena, FlatNode, LiteralMatch, NodeIndex,
    OxcDecoded, PieceHandle, PieceRef, PropIndex, PropValue, RawLeaf, SemanticNodeIndex,
    VisitDepth, VisitorStack,
};
use crate::domain::bindings::constants::{READ_WRITE, TYPE, VALUE, WRITE};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    FLOAT_NUMBER, INTEGER_NUMBER, NUMERIC_KIND, NUMERIC_VALUE, REDECLARATION_OF,
    REFERENCE_DECLARATION, REFERENCE_FLAGS,
};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::types::{FlowWant, SiblingHandle};
use oxc_ast::AstKind;
use oxc_ast::ast::FormalParameter;
use oxc_semantic::{ReferenceId, Scoping};
use oxc_span::{GetSpan as _, Span};
use ryo_language::{FloatBits, NameText, Offset};

/// `ESTree` stores a binding's annotation inside the binding, including its range.
pub(in super::super) fn annotate(arena: &mut FlatArena, piece: NodeIndex) {
    let mut prev = PieceHandle(NO_INDEX);
    let mut cur = node_at(arena, piece).map_or(PieceHandle(NO_INDEX), |node| node.first_child);
    let mut found = None;
    while let Some(target) = piece_ref(cur) {
        let next = next_sibling(arena, cur);
        if let PieceRef::Node(child_idx) = target
            && node_at(arena, child_idx)
                .is_some_and(|child| child.kind == Kind::Node(Node::TSTypeAnnotation))
        {
            unlink_child(arena, piece, prev, cur, next);
            found = Some(child_idx);
            break;
        }
        prev = cur;
        cur = next;
    }
    let Some(annotation) = found else {
        return;
    };
    let ann_end = node_at(arena, annotation).map_or(0_u32, |node| node.span.end);
    let mut scan = node_at(arena, piece).map_or(PieceHandle(NO_INDEX), |node| node.first_child);
    while let Some(target) = piece_ref(scan) {
        if let PieceRef::Node(candidate) = target
            && node_at(arena, candidate)
                .is_some_and(|child| child.kind != Kind::Node(Node::Decorator))
        {
            if let Some(binding) = node_at_mut(arena, candidate) {
                binding.span.end = ann_end;
            }
            append_child(arena, candidate, node_handle(annotation));
            return;
        }
        scan = next_sibling(arena, scan);
    }
}

/// Normalize parser wrappers whose children belong to a standard node.
/// Finish a node only after its typed visitor has normalized the native form.
pub(in super::super) fn normalized<'buf>(
    projection: &mut VisitorStack<'buf>,
    visit: impl FnOnce(&mut VisitorStack<'buf>),
    normalize: impl FnOnce(&mut FlatArena, FlowWant, NodeIndex),
) {
    let previous = projection
        .deferred
        .replace(VisitDepth(projection.open.len()));
    visit(projection);
    projection.deferred = previous;
    if let Some(piece) = projection.open.pop() {
        let piece = NodeIndex(piece.0);
        let flow = projection.flow;
        normalize(&mut projection.arena, flow, piece);
        attach(projection, piece);
    }
}

/// Stably sorts `piece`'s child list by `(start, Reverse(end))` reusing `scratch`.
fn sort_children(arena: &mut FlatArena, piece: NodeIndex, scratch: &mut Vec<SiblingHandle>) {
    let Some(range) = node_at(arena, piece).map(|node| ChildRange {
        first: node.first_child,
        last: node.last_child,
    }) else {
        return;
    };
    if range.first.0 == NO_INDEX || range.first == range.last {
        return;
    }
    let second = next_sibling(arena, range.first);
    if second == range.last {
        let first_span = span_of(arena, range.first);
        let second_span = span_of(arena, second);
        if (second_span.start, std::cmp::Reverse(second_span.end))
            < (first_span.start, std::cmp::Reverse(first_span.end))
        {
            set_next_sibling(arena, second, range.first);
            set_next_sibling(arena, range.first, PieceHandle(NO_INDEX));
            if let Some(node) = node_at_mut(arena, piece) {
                node.first_child = second;
                node.last_child = range.first;
            }
        }
        return;
    }
    scratch.clear();
    let mut cur = range.first;
    while cur.0 != NO_INDEX {
        scratch.push(SiblingHandle(cur.0));
        cur = next_sibling(arena, cur);
    }
    scratch.sort_by_key(|&handle| {
        let span = span_of(arena, PieceHandle(handle.0));
        (span.start, std::cmp::Reverse(span.end))
    });
    for pair in scratch.windows(2) {
        if let [left, right] = *pair {
            set_next_sibling(arena, PieceHandle(left.0), PieceHandle(right.0));
        }
    }
    if let (Some(&new_first), Some(&new_last)) = (scratch.first(), scratch.last()) {
        set_next_sibling(arena, PieceHandle(new_last.0), PieceHandle(NO_INDEX));
        if let Some(node) = node_at_mut(arena, piece) {
            node.first_child = PieceHandle(new_first.0);
            node.last_child = PieceHandle(new_last.0);
        }
    }
    scratch.clear();
}

/// Preserve source ordering while attaching a completed standard node or transparent wrapper without extra allocation.
pub(in super::super) fn attach(projection: &mut VisitorStack<'_>, piece: NodeIndex) {
    sort_children(&mut projection.arena, piece, projection.sort_scratch);
    let Some((kind, children)) = node_at(&projection.arena, piece).map(|node| {
        (
            node.kind,
            ChildRange {
                first: node.first_child,
                last: node.last_child,
            },
        )
    }) else {
        return;
    };
    if let Some(&parent) = projection.open.last() {
        let parent = NodeIndex(parent.0);
        if matches!(kind, Kind::Node(_)) {
            append_child(&mut projection.arena, parent, node_handle(piece));
        } else {
            splice_children(&mut projection.arena, parent, children);
        }
    } else if matches!(kind, Kind::Node(_)) {
        if projection.root.is_none() {
            projection.root = Some(piece);
        }
    } else {
        let mut cur = children.first;
        while let Some(target) = piece_ref(cur) {
            let next = next_sibling(&projection.arena, cur);
            if let PieceRef::Node(child_idx) = target
                && projection.root.is_none()
            {
                projection.root = Some(child_idx);
            }
            cur = next;
        }
    }
}

/// JSX names have their own standard identity even where Oxc uses an identifier child.
pub(in super::super) fn jsx_names(arena: &mut FlatArena, _flow: FlowWant, piece: NodeIndex) {
    let mut cur = node_at(arena, piece).map_or(PieceHandle(NO_INDEX), |node| node.first_child);
    while let Some(target) = piece_ref(cur) {
        let next = next_sibling(arena, cur);
        if let PieceRef::Node(child_idx) = target
            && let Some(child) = node_at_mut(arena, child_idx)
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
    let mut cur = node_at(arena, piece).map_or(PieceHandle(NO_INDEX), |node| node.first_child);
    while let Some(target) = piece_ref(cur) {
        let next = next_sibling(arena, cur);
        set_next_sibling(arena, cur, PieceHandle(NO_INDEX));
        let is_decorator = matches!(target, PieceRef::Node(child_idx) if node_at(arena, child_idx)
            .is_some_and(|child| child.kind == Kind::Node(Node::Decorator)));
        if is_decorator {
            if dec_first.0 == NO_INDEX {
                dec_first = cur;
            } else {
                set_next_sibling(arena, dec_last, cur);
            }
            dec_last = cur;
        } else {
            if other_first.0 == NO_INDEX {
                other_first = cur;
            } else {
                set_next_sibling(arena, other_last, cur);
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
    flow: FlowWant,
    piece: NodeIndex,
    parameter: &FormalParameter<'_>,
) {
    annotate(arena, piece);
    let split = split_decorators(arena, piece);
    if let Some(node) = node_at_mut(arena, piece) {
        node.first_child = split.others.first;
        node.last_child = split.others.last;
    }
    if parameter.optional
        && parameter.type_annotation.is_none()
        && let Some(PieceRef::Node(binding_idx)) = piece_ref(split.others.first)
        && let Some(binding) = node_at_mut(arena, binding_idx)
    {
        binding.span.end = parameter
            .initializer
            .as_ref()
            .map_or(parameter.span.end, |_| parameter.pattern.span().end + 1_u32);
    }
    let property = parameter.accessibility.is_some() || parameter.readonly || parameter.r#override;
    let whole = node_at(arena, piece).map_or(Span::new(0_u32, 0_u32), |node| node.span);
    if parameter.initializer.is_some()
        && let Some(node) = node_at_mut(arena, piece)
    {
        node.kind = Kind::Node(Node::AssignmentPattern);
        node.span.start = parameter.pattern.span().start;
    }
    if property {
        let old = node_at(arena, piece).copied();
        let old_sem_id = semantic_id_of(arena, piece);
        if let Some(node) = node_at_mut(arena, piece) {
            node.kind = Kind::Node(Node::TSParameterProperty);
            node.span = whole;
            node.first_child = PieceHandle(NO_INDEX);
            node.last_child = PieceHandle(NO_INDEX);
            node.first_prop = PropIndex(NO_INDEX);
        }
        clear_semantic_id(arena, piece);
        if let Some(argument) = old {
            if matches!(argument.kind, Kind::Node(_)) {
                let arg_index = NodeIndex(u32::try_from(arena.nodes.len()).unwrap_or(NO_INDEX));
                arena.nodes.push(FlatNode {
                    next_sibling: PieceHandle(NO_INDEX),
                    ..argument
                });
                if flow == FlowWant::Needed {
                    let pushed = match old_sem_id {
                        Some(id) => id,
                        None => SemanticNodeIndex(NO_INDEX),
                    };
                    arena.node_ids.push(pushed);
                }
                append_child(arena, piece, node_handle(arg_index));
            } else {
                splice_children(
                    arena,
                    piece,
                    ChildRange {
                        first: argument.first_child,
                        last: argument.last_child,
                    },
                );
            }
        }
        splice_children(arena, piece, split.decorators);
    } else if parameter.initializer.is_some() {
        splice_children(arena, piece, split.decorators);
    } else if let Some(PieceRef::Node(binding_idx)) = piece_ref(split.others.first) {
        splice_children(arena, binding_idx, split.decorators);
    } else {
        // A parameter with no binding child has no node to hold its decorators.
    }
}

/// Expression-bodied arrows omit the parser's block and expression-statement wrappers.
pub(in super::super) fn expression_body(arena: &mut FlatArena, _flow: FlowWant, piece: NodeIndex) {
    let mut prev = PieceHandle(NO_INDEX);
    let mut cur = node_at(arena, piece).map_or(PieceHandle(NO_INDEX), |node| node.first_child);
    let mut found = None;
    while let Some(target) = piece_ref(cur) {
        let next = next_sibling(arena, cur);
        if let PieceRef::Node(child_idx) = target
            && node_at(arena, child_idx)
                .is_some_and(|child| child.kind == Kind::Node(Node::BlockStatement))
        {
            unlink_child(arena, piece, prev, cur, next);
            found = Some(child_idx);
            break;
        }
        prev = cur;
        cur = next;
    }
    let Some(block) = found else {
        return;
    };
    let mut stmt = node_at(arena, block).map_or(PieceHandle(NO_INDEX), |node| node.first_child);
    while let Some(target) = piece_ref(stmt) {
        let next_stmt = next_sibling(arena, stmt);
        if let PieceRef::Node(stmt_idx) = target
            && let Some(children) = node_at(arena, stmt_idx).map(|node| ChildRange {
                first: node.first_child,
                last: node.last_child,
            })
        {
            splice_children(arena, piece, children);
        }
        stmt = next_stmt;
    }
}

/// Checks whether `node` has a direct `Literal` AST child with exact byte range `span`.
fn has_literal_child(arena: &FlatArena, node: NodeIndex, span: Span) -> LiteralMatch {
    let mut cur = node_at(arena, node).map_or(PieceHandle(NO_INDEX), |entry| entry.first_child);
    while let Some(target) = piece_ref(cur) {
        if let PieceRef::Node(child_idx) = target
            && node_at(arena, child_idx)
                .is_some_and(|child| child.kind == Kind::Node(Node::Literal) && child.span == span)
        {
            return LiteralMatch::Present;
        }
        cur = next_sibling(arena, cur);
    }
    LiteralMatch::Absent
}

/// Put a leaf under the first deepest AST node containing its range, iteratively without stack recursion.
pub(in super::super) fn insert_leaf(
    arena: &mut FlatArena,
    cursors: &mut [SiblingHandle],
    root: NodeIndex,
    mut raw: RawLeaf,
) {
    let mut current = root;
    loop {
        let Some(node_kind) = node_at(arena, current).map(|node| node.kind) else {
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
        while let Some(target) = piece_ref(cursor) {
            let child_idx = match target {
                PieceRef::Leaf(_) => {
                    cursor = next_sibling(arena, cursor);
                    if let Some(slot) = cursors.get_mut(cursor_slot) {
                        *slot = SiblingHandle(cursor.0);
                    }
                    continue;
                }
                PieceRef::Node(index) => index,
            };
            let Some(child) = node_at_mut(arena, child_idx) else {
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
        let leaf_idx = alloc_leaf(arena, raw);
        append_child(arena, current, leaf_handle(leaf_idx));
        return;
    }
}

/// The meta and the property of a meta property at `span` (`import.meta`, `new.target`).
pub(in super::super) fn meta_words(
    projection: &mut VisitorStack<'_>,
    span: Span,
    words: [NameText<'static>; 2],
) -> [NodeIndex; 2] {
    let [meta, property] = words;
    let meta_end = span.start + u32::try_from(<&str>::from(meta).len()).unwrap_or(0_u32);
    let property_start = span.end - u32::try_from(<&str>::from(property).len()).unwrap_or(0_u32);
    let spans = [
        Span::new(span.start, meta_end),
        Span::new(property_start, span.end),
    ];
    for (word, word_span) in words.into_iter().zip(spans) {
        let range = push_decoded(&mut projection.arena, word);
        projection.decoded.push(OxcDecoded {
            span: word_span,
            range,
            token_kind: Token::Identifier,
        });
    }
    let flow = projection.flow;
    spans.map(|word_span| {
        alloc_node(
            &mut projection.arena,
            flow,
            Kind::Node(Node::Identifier),
            word_span,
            PropIndex(NO_INDEX),
            SemanticNodeIndex(NO_INDEX),
        )
    })
}

/// The scalar properties the parser gives the node `kind`, returning the linked-list head in `arena.properties`.
pub(in super::super) fn node_properties(
    arena: &mut FlatArena,
    scoping: Option<&Scoping>,
    kind: AstKind<'_>,
) -> PropIndex {
    let mut head = PropIndex(NO_INDEX);
    if let Some(scoping) = scoping {
        head = push_semantic_properties(arena, scoping, kind, head);
    }
    push_numeric_properties(arena, kind, head)
}

/// Where the name the reference `id` resolves to is first declared.
pub(in super::super) fn declaration_start(scoping: &Scoping, id: ReferenceId) -> Option<Offset> {
    scoping
        .get_reference(id)
        .symbol_id()
        .map(|symbol| Offset::from(scoping.symbol_span(symbol).start))
}

/// What the semantic pass says of the node `kind`, as owned properties in `arena.properties`.
fn push_semantic_properties(
    arena: &mut FlatArena,
    scoping: &Scoping,
    kind: AstKind<'_>,
    mut head: PropIndex,
) -> PropIndex {
    if let AstKind::IdentifierReference(identifier_ref) = kind
        && let Some(id) = identifier_ref.reference_id.get()
    {
        let reference = scoping.get_reference(id);
        let word = match (reference.is_read(), reference.is_write()) {
            (true, true) => READ_WRITE,
            (false, true) => WRITE,
            (true, false) => VALUE,
            (false, false) => TYPE,
        };
        if let Some(declared) = declaration_start(scoping, id) {
            head = push_prop(
                arena,
                head,
                REFERENCE_DECLARATION,
                PropValue::Offset(declared),
            );
        }
        head = push_prop(
            arena,
            head,
            REFERENCE_FLAGS,
            PropValue::Static(NameText::from(word)),
        );
    }
    if let AstKind::BindingIdentifier(binding) = kind
        && let Some(symbol) = binding.symbol_id.get()
        && scoping.symbol_span(symbol) != binding.span
    {
        head = push_prop(
            arena,
            head,
            REDECLARATION_OF,
            PropValue::Offset(Offset::from(scoping.symbol_span(symbol).start)),
        );
    }
    head
}

/// Preserve unlexed bytes as whitespace only when ECMAScript classifies them that way.
pub(in super::super) fn gap(
    arena: &mut FlatArena,
    cursors: &mut [SiblingHandle],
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
        head = push_prop(
            arena,
            head,
            NUMERIC_VALUE,
            PropValue::Float(FloatBits::from(literal.value.to_bits())),
        );
        head = push_prop(
            arena,
            head,
            NUMERIC_KIND,
            PropValue::Static(NameText::from(FLOAT_NUMBER)),
        );
    } else if let AstKind::BigIntLiteral(literal) = kind {
        let range = intern_text(arena, NameText::from(literal.value.as_str()));
        head = push_prop(arena, head, NUMERIC_VALUE, PropValue::Pooled(range));
        head = push_prop(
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
