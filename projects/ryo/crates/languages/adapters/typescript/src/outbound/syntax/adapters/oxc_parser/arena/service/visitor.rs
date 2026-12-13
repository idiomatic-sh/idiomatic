//! Normalize typed Oxc nodes and decoded spellings while filling the flat arena.

use super::super::super::constants::{IMPORT_META, IMPORT_OPTIONS_KEY, NEW_TARGET, NO_INDEX};
use super::super::super::schemas::node_kind;
use super::super::super::types::{
    ChildRange, CollectDecoded, DecoratorSplit, FlatArena, FlatNode, NodeIndex, OxcDecoded,
    PieceHandle, PieceRef, PropIndex, PropValue, SemanticNodeIndex, TrackNodes, VisitDepth,
    VisitorStack,
};
use super::{
    alloc_node, append_child, clear_semantic_id, intern_text, next_sibling, node_at, node_at_mut,
    node_handle, piece_ref, push_decoded, push_prop, semantic_id_of, set_next_sibling, span_of,
    splice_children, unlink_child,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{FLOAT_NUMBER, INTEGER_NUMBER, NUMERIC_KIND, NUMERIC_VALUE};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::types::SiblingHandle;
use oxc_ast::{
    AstKind,
    ast::{
        ArrowFunctionExpression, FormalParameter, FormalParameterRest, ImportMeta, JSXAttribute,
        JSXClosingElement, JSXMemberExpression, JSXNamespacedName, JSXOpeningElement, NewTarget,
        TSGlobalDeclaration, VariableDeclarator,
    },
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan as _, Span};
use ryo_language::{FloatBits, NameText};

/// `ESTree` stores a binding's annotation inside the binding, including its range.
fn annotate(arena: &mut FlatArena, piece: NodeIndex) {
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
fn normalized<'buf>(
    projection: &mut VisitorStack<'buf>,
    visit: impl FnOnce(&mut VisitorStack<'buf>),
    normalize: impl FnOnce(&mut FlatArena, TrackNodes, NodeIndex),
) {
    let previous = projection
        .deferred
        .replace(VisitDepth(projection.open.len()));
    visit(projection);
    projection.deferred = previous;
    if let Some(piece) = projection.open.pop() {
        let piece = NodeIndex(piece.0);
        let track_nodes = projection.track_nodes;
        normalize(projection.arena, track_nodes, piece);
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
fn attach(projection: &mut VisitorStack<'_>, piece: NodeIndex) {
    sort_children(projection.arena, piece, projection.sort_scratch);
    let Some((kind, children)) = node_at(projection.arena, piece).map(|node| {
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
            append_child(projection.arena, parent, node_handle(piece));
        } else {
            splice_children(projection.arena, parent, children);
        }
    } else if matches!(kind, Kind::Node(_)) {
        if projection.root.is_none() {
            projection.root = Some(piece);
        }
    } else {
        let mut cur = children.first;
        while let Some(target) = piece_ref(cur) {
            let next = next_sibling(projection.arena, cur);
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
fn jsx_names(arena: &mut FlatArena, _track_nodes: TrackNodes, piece: NodeIndex) {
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
fn parameter(
    arena: &mut FlatArena,
    track_nodes: TrackNodes,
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
                if track_nodes == TrackNodes::Yes {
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
fn expression_body(arena: &mut FlatArena, _track_nodes: TrackNodes, piece: NodeIndex) {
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

/// The meta and the property of a meta property at `span` (`import.meta`, `new.target`).
fn meta_words(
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
    if projection.collect_decoded == CollectDecoded::Yes {
        for (word, word_span) in words.into_iter().zip(spans) {
            let range = push_decoded(projection.arena, word);
            projection.decoded.push(OxcDecoded {
                span: word_span,
                range,
                token_kind: Token::Identifier,
            });
        }
    }
    let track_nodes = projection.track_nodes;
    spans.map(|word_span| {
        alloc_node(
            projection.arena,
            track_nodes,
            Kind::Node(Node::Identifier),
            word_span,
            PropIndex(NO_INDEX),
            SemanticNodeIndex(NO_INDEX),
        )
    })
}

/// The scalar properties the parser gives the node `kind`, returning the linked-list head in `arena.properties`.
fn node_properties(arena: &mut FlatArena, kind: AstKind<'_>) -> PropIndex {
    push_numeric_properties(arena, kind, PropIndex(NO_INDEX))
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

impl<'a> Visit<'a> for VisitorStack<'_> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        if self.collect_decoded == CollectDecoded::Yes {
            collect_decoded_for_node(self, kind);
        }
        let first_prop = if self.collect_decoded == CollectDecoded::Yes {
            node_properties(self.arena, kind)
        } else {
            PropIndex(NO_INDEX)
        };
        let sem_node_id = if self.track_nodes == TrackNodes::Yes {
            SemanticNodeIndex(u32::try_from(kind.node_id().index()).unwrap_or(NO_INDEX))
        } else {
            SemanticNodeIndex(NO_INDEX)
        };
        let index = alloc_node(
            self.arena,
            self.track_nodes,
            node_kind(kind).map_or(Kind::Extra(Extra::Error), Kind::Node),
            kind.span(),
            first_prop,
            sem_node_id,
        );
        self.open.push(SiblingHandle(index.0));
    }

    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
        normalized(
            self,
            |projection| walk::walk_jsx_attribute(projection, it),
            jsx_names,
        );
    }
    fn visit_jsx_opening_element(&mut self, it: &JSXOpeningElement<'a>) {
        normalized(
            self,
            |projection| walk::walk_jsx_opening_element(projection, it),
            jsx_names,
        );
    }
    fn visit_jsx_closing_element(&mut self, it: &JSXClosingElement<'a>) {
        normalized(
            self,
            |projection| walk::walk_jsx_closing_element(projection, it),
            jsx_names,
        );
    }
    fn visit_jsx_member_expression(&mut self, it: &JSXMemberExpression<'a>) {
        normalized(
            self,
            |projection| walk::walk_jsx_member_expression(projection, it),
            jsx_names,
        );
    }
    fn visit_jsx_namespaced_name(&mut self, it: &JSXNamespacedName<'a>) {
        normalized(
            self,
            |projection| walk::walk_jsx_namespaced_name(projection, it),
            jsx_names,
        );
    }
    fn visit_import_meta(&mut self, it: &ImportMeta) {
        let words = meta_words(self, it.span, IMPORT_META.map(NameText::from));
        normalized(
            self,
            |projection| walk::walk_import_meta(projection, it),
            |arena, _track_nodes, piece| {
                for word in words {
                    append_child(arena, piece, node_handle(word));
                }
            },
        );
    }
    fn visit_new_target(&mut self, it: &NewTarget) {
        let words = meta_words(self, it.span, NEW_TARGET.map(NameText::from));
        normalized(
            self,
            |projection| walk::walk_new_target(projection, it),
            |arena, _track_nodes, piece| {
                for word in words {
                    append_child(arena, piece, node_handle(word));
                }
            },
        );
    }
    fn visit_ts_global_declaration(&mut self, it: &TSGlobalDeclaration<'a>) {
        normalized(
            self,
            |projection| walk::walk_ts_global_declaration(projection, it),
            |arena, track_nodes, piece| {
                let global = alloc_node(
                    arena,
                    track_nodes,
                    Kind::Node(Node::Identifier),
                    it.global_span,
                    PropIndex(NO_INDEX),
                    SemanticNodeIndex(NO_INDEX),
                );
                append_child(arena, piece, node_handle(global));
            },
        );
    }
    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        normalized(
            self,
            |projection| walk::walk_variable_declarator(projection, it),
            |arena, _track_nodes, piece| annotate(arena, piece),
        );
    }
    fn visit_formal_parameter(&mut self, it: &FormalParameter<'a>) {
        normalized(
            self,
            |projection| walk::walk_formal_parameter(projection, it),
            |arena, track_nodes, piece| parameter(arena, track_nodes, piece, it),
        );
    }
    fn visit_formal_parameter_rest(&mut self, it: &FormalParameterRest<'a>) {
        normalized(
            self,
            |projection| walk::walk_formal_parameter_rest(projection, it),
            |arena, _track_nodes, piece| {
                annotate(arena, piece);
                if let Some(node) = node_at_mut(arena, piece) {
                    node.kind = Kind::Extra(Extra::Error);
                }
            },
        );
    }
    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        if it.expression {
            normalized(
                self,
                |projection| walk::walk_arrow_function_expression(projection, it),
                expression_body,
            );
        } else {
            walk::walk_arrow_function_expression(self, it);
        }
    }
    fn leave_node(&mut self, _node: AstKind<'a>) {
        if self
            .deferred
            .as_ref()
            .is_some_and(|depth| self.open.len() == depth.0 + 1_usize)
        {
            return;
        }
        if let Some(piece) = self.open.pop() {
            attach(self, NodeIndex(piece.0));
        }
    }
}

/// Records parser-decoded spellings for identifiers, private identifiers, templates, and strings.
fn collect_decoded_for_node(stack: &mut VisitorStack<'_>, kind: AstKind<'_>) {
    if let Some(value) = kind.identifier_name() {
        let import_options = value == IMPORT_OPTIONS_KEY
            && stack
                .open
                .iter()
                .rev()
                .take(3)
                .filter_map(|&idx| node_at(stack.arena, NodeIndex(idx.0)).map(|node| node.kind))
                .eq([
                    Kind::Node(Node::Property),
                    Kind::Node(Node::ObjectExpression),
                    Kind::Node(Node::TSImportType),
                ]);
        let range = push_decoded(stack.arena, NameText::from(value.as_str()));
        stack.decoded.push(OxcDecoded {
            span: kind.span(),
            range,
            token_kind: if import_options {
                Token::Keyword
            } else {
                Token::Identifier
            },
        });
    }
    if let Some(value) = kind.as_private_identifier() {
        let range = push_decoded(stack.arena, NameText::from(value.name.as_str()));
        stack.decoded.push(OxcDecoded {
            span: value.span,
            range,
            token_kind: Token::PrivateIdentifier,
        });
    }
    if let AstKind::TemplateLiteral(template) = kind
        && template.expressions.is_empty()
        && !stack.open.last().is_some_and(|&idx| {
            node_at(stack.arena, NodeIndex(idx.0))
                .is_some_and(|node| node.kind == Kind::Node(Node::TaggedTemplateExpression))
        })
        && let [quasi] = template.quasis.as_slice()
        && let Some(cooked) = &quasi.value.cooked
    {
        let range = push_decoded(stack.arena, NameText::from(cooked.as_str()));
        stack.decoded.push(OxcDecoded {
            span: template.span,
            range,
            token_kind: Token::Template,
        });
    }
    if let AstKind::StringLiteral(literal) = kind {
        let range = push_decoded(stack.arena, NameText::from(literal.value.as_str()));
        stack.decoded.push(OxcDecoded {
            span: literal.span,
            range,
            token_kind: Token::String,
        });
    }
}
