//! The projection of the adapter: `annotate`, `normalized`, `attach`, `jsx_names` and more.

use super::super::constants::ZERO_TEXT;
use super::super::types::{
    Carries, ChildCursor, NodeProperty, OxcDecoded, OxcPiece, Text, VisitDepth, VisitorStack,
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
use oxc_allocator::{Allocator, Vec as ArenaVec};
use oxc_ast::AstKind;
use oxc_ast::ast::FormalParameter;
use oxc_semantic::{ReferenceId, Scoping};
use oxc_span::{GetSpan as _, Span};
use ryo_language::{Decoded as _, DecodedService, FloatBits, FloatBuffer, NameText, Offset};

/// `ESTree` stores a binding's annotation inside the binding, including its range.
pub(in super::super) fn annotate(piece: &mut OxcPiece<'_>) {
    if let Some(index) = piece
        .children
        .iter()
        .position(|child| child.kind == Kind::Node(Node::TSTypeAnnotation))
    {
        let annotation = piece.children.remove(index);
        if let Some(binding) = piece
            .children
            .iter_mut()
            .find(|child| child.kind != Kind::Node(Node::Decorator))
        {
            binding.span.end = annotation.span.end;
            binding.children.push(annotation);
        }
    }
}

/// Normalize parser wrappers whose children belong to a standard node.
/// Finish a node only after its typed visitor has normalized the native form.
pub(in super::super) fn normalized<'a>(
    projection: &mut VisitorStack<'a>,
    visit: impl FnOnce(&mut VisitorStack<'a>),
    normalize: impl FnOnce(&mut OxcPiece<'a>),
) {
    let previous = projection
        .deferred
        .replace(VisitDepth(projection.open.len()));
    visit(projection);
    projection.deferred = previous;
    if let Some(mut piece) = projection.open.pop() {
        normalize(&mut piece);
        attach(projection, piece);
    }
}

/// Preserve source ordering while attaching a completed standard node or transparent wrapper without extra Vec allocation.
pub(in super::super) fn attach<'a>(projection: &mut VisitorStack<'a>, mut piece: OxcPiece<'a>) {
    piece
        .children
        .sort_by_key(|child| (child.span.start, std::cmp::Reverse(child.span.end)));
    let target = match projection.open.last_mut() {
        Some(parent) => &mut parent.children,
        None => &mut projection.roots,
    };
    if matches!(piece.kind, Kind::Node(_)) {
        target.push(piece);
    } else {
        target.extend(piece.children);
    }
}

/// JSX names have their own standard identity even where Oxc uses an identifier child.
pub(in super::super) fn jsx_names(piece: &mut OxcPiece<'_>) {
    for child in &mut piece.children {
        if child.kind == Kind::Node(Node::Identifier) {
            child.kind = Kind::Node(Node::JSXIdentifier);
        }
    }
}

/// Bind annotations, decorators and default values to the standard parameter node.
pub(in super::super) fn parameter<'a>(
    allocator: &'a Allocator,
    piece: &mut OxcPiece<'a>,
    parameter: &FormalParameter<'_>,
) {
    annotate(piece);
    let child_count = piece.children.len();
    let mut decorators = ArenaVec::new_in(&allocator);
    let old_children = std::mem::replace(
        &mut piece.children,
        ArenaVec::with_capacity_in(child_count, &allocator),
    );
    for child in old_children {
        if child.kind == Kind::Node(Node::Decorator) {
            decorators.push(child);
        } else {
            piece.children.push(child);
        }
    }
    if parameter.optional
        && parameter.type_annotation.is_none()
        && let Some(binding) = piece.children.first_mut()
    {
        binding.span.end = parameter
            .initializer
            .as_ref()
            .map_or(parameter.span.end, |_| parameter.pattern.span().end + 1);
    }
    let property = parameter.accessibility.is_some() || parameter.readonly || parameter.r#override;
    let whole = piece.span;
    if parameter.initializer.is_some() {
        piece.kind = Kind::Node(Node::AssignmentPattern);
        piece.span.start = parameter.pattern.span().start;
    }
    if property {
        let argument = std::mem::replace(
            piece,
            leaf(allocator, Kind::Node(Node::TSParameterProperty), whole),
        );
        if matches!(argument.kind, Kind::Node(_)) {
            piece.children.push(argument);
        } else {
            piece.children.extend(argument.children);
        }
        piece.children.extend(decorators);
    } else if parameter.initializer.is_some() {
        piece.children.extend(decorators);
    } else if let Some(binding) = piece.children.first_mut() {
        binding.children.extend(decorators);
    } else {
        // A parameter with no binding child has no node to hold its decorators.
    }
}

/// Expression-bodied arrows omit the parser's block and expression-statement wrappers.
pub(in super::super) fn expression_body(piece: &mut OxcPiece<'_>) {
    if let Some(index) = piece
        .children
        .iter()
        .position(|child| child.kind == Kind::Node(Node::BlockStatement))
    {
        let block = piece.children.remove(index);
        for statement in block.children {
            piece.children.extend(statement.children);
        }
    }
}

/// Put a token under the first deepest AST node containing its range.
pub(in super::super) fn insert<'a>(node: &mut OxcPiece<'a>, mut token: OxcPiece<'a>) {
    if node.kind == Kind::Node(Node::JSXAttribute)
        && token.kind == Kind::Token(Token::String)
        && node
            .children
            .iter()
            .any(|child| child.kind == Kind::Node(Node::Literal) && child.span == token.span)
    {
        token.kind = Kind::Token(Token::JsxText);
    }
    while let Some(child) = node.children.get_mut(node.cursor.0) {
        if child.kind == Kind::Node(Node::TemplateElement)
            && token.kind == Kind::Token(Token::Template)
            && token.span.start <= child.span.start
            && child.span.end <= token.span.end
        {
            child.span = token.span;
        }
        if matches!(child.kind, Kind::Node(_))
            && child.span.start <= token.span.start
            && child.span.end >= token.span.end
        {
            insert(child, token);
            return;
        }
        if matches!(child.kind, Kind::Node(_)) && child.span.start > token.span.start {
            break;
        }
        node.cursor.0 += 1;
    }
    if node.kind == Kind::Node(Node::JSXIdentifier)
        && matches!(token.kind, Kind::Token(Token::Identifier | Token::Keyword))
    {
        token.kind = Kind::Token(Token::JsxIdentifier);
    }
    if node.kind == Kind::Node(Node::Identifier)
        && token.kind == Kind::Token(Token::Keyword)
        && matches!(token.text, Text::Source)
    {
        token.kind = Kind::Token(Token::Identifier);
    }
    node.children.push(token);
}

/// The meta and the property of a meta property at `span` (`import.meta`, `new.target`).
pub(in super::super) fn meta_words<'a>(
    projection: &mut VisitorStack<'a>,
    span: Span,
    words: [NameText<'static>; 2],
) -> [OxcPiece<'a>; 2] {
    let [meta, property] = words;
    let meta_end = span.start + u32::try_from(<&str>::from(meta).len()).unwrap_or(0);
    let property_start = span.end - u32::try_from(<&str>::from(property).len()).unwrap_or(0);
    let spans = [
        Span::new(span.start, meta_end),
        Span::new(property_start, span.end),
    ];
    for (word, word_span) in words.into_iter().zip(spans) {
        projection.decoded.push(OxcDecoded {
            span: word_span,
            value: word,
            token_kind: Token::Identifier,
        });
    }
    let allocator = projection.allocator;
    spans.map(|word_span| leaf(allocator, Kind::Node(Node::Identifier), word_span))
}

/// A token or gap with the source spelling.
pub(in super::super) fn leaf(allocator: &Allocator, kind: Kind, span: Span) -> OxcPiece<'_> {
    OxcPiece {
        kind,
        span,
        children: ArenaVec::new_in(&allocator),
        text: Text::Source,
        cursor: ChildCursor(0),
        properties: ArenaVec::new_in(&allocator),
        carries: Carries::Nothing,
        node: None,
    }
}

/// Formats `offset` into `allocator` without a system heap allocation.
fn alloc_offset(allocator: &Allocator, offset: Offset) -> NameText<'_> {
    let mut value = u32::from(offset);
    let mut digits = [0_u8; 10];
    let mut pos = digits.len();
    loop {
        pos -= 1;
        if let Some(slot) = digits.get_mut(pos) {
            *slot = b'0' + u8::try_from(value % 10).unwrap_or(0);
        }
        value /= 10;
        if value == 0 {
            break;
        }
    }
    let text =
        std::str::from_utf8(digits.get(pos..).unwrap_or(ZERO_TEXT.as_bytes())).unwrap_or(ZERO_TEXT);
    NameText::from(allocator.alloc_str(text))
}

/// The scalar properties the parser gives the node `kind`.
pub(in super::super) fn node_properties<'a>(
    allocator: &'a Allocator,
    scoping: &Scoping,
    kind: AstKind<'a>,
) -> ArenaVec<'a, NodeProperty<'a>> {
    let mut properties = ArenaVec::new_in(&allocator);
    push_semantic_properties(allocator, scoping, kind, &mut properties);
    push_numeric_properties(allocator, kind, &mut properties);
    properties
}

/// Where the name the reference `id` resolves to is first declared.
pub(in super::super) fn declaration_start(scoping: &Scoping, id: ReferenceId) -> Option<Offset> {
    scoping
        .get_reference(id)
        .symbol_id()
        .map(|symbol| Offset::from(scoping.symbol_span(symbol).start))
}

/// What the semantic pass says of the node `kind`, as the properties the domain reads.
fn push_semantic_properties<'a>(
    allocator: &'a Allocator,
    scoping: &Scoping,
    kind: AstKind<'a>,
    properties: &mut ArenaVec<'a, NodeProperty<'a>>,
) {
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
        properties.push(NodeProperty {
            id: REFERENCE_FLAGS,
            value: NameText::from(word),
        });
        if let Some(declared) = declaration_start(scoping, id) {
            properties.push(NodeProperty {
                id: REFERENCE_DECLARATION,
                value: alloc_offset(allocator, declared),
            });
        }
    }
    if let AstKind::BindingIdentifier(binding) = kind
        && let Some(symbol) = binding.symbol_id.get()
        && scoping.symbol_span(symbol) != binding.span
    {
        properties.push(NodeProperty {
            id: REDECLARATION_OF,
            value: alloc_offset(allocator, Offset::from(scoping.symbol_span(symbol).start)),
        });
    }
}

/// Preserve unlexed bytes as whitespace only when ECMAScript classifies them that way.
pub(in super::super) fn gap<'a>(
    allocator: &'a Allocator,
    root: &mut OxcPiece<'a>,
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
            insert(
                root,
                leaf(allocator, Kind::Extra(before), Span::new(from, at)),
            );
            from = at;
        }
        previous = Some(kind);
    }
    if let Some(kind) = previous {
        insert(
            root,
            leaf(allocator, Kind::Extra(kind), Span::new(from, end)),
        );
    }
}

/// The numeric kind and value the parser decoded for a numeric literal, as the node's properties.
fn push_numeric_properties<'a>(
    allocator: &'a Allocator,
    kind: AstKind<'a>,
    properties: &mut ArenaVec<'a, NodeProperty<'a>>,
) {
    let (numeric, value) = if let AstKind::NumericLiteral(literal) = kind {
        let mut buffer = FloatBuffer::default();
        let text =
            DecodedService.binary64_text(FloatBits::from(literal.value.to_bits()), &mut buffer);
        (
            NameText::from(FLOAT_NUMBER),
            NameText::from(allocator.alloc_str(<&str>::from(text))),
        )
    } else if let AstKind::BigIntLiteral(literal) = kind {
        (
            NameText::from(INTEGER_NUMBER),
            NameText::from(literal.value.as_str()),
        )
    } else {
        return;
    };
    properties.push(NodeProperty {
        id: NUMERIC_KIND,
        value: numeric,
    });
    properties.push(NodeProperty {
        id: NUMERIC_VALUE,
        value,
    });
}
