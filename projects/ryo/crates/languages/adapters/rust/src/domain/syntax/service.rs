//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no
//! ports. It maps a kind to the number the element table holds and back, says its name, and moves
//! about a file's syntax tree: a position is an element of the table; its kind is the language's own.

use super::constants::{
    BLOCK_CLOSE, BLOCK_OPEN, EMPTY_BLOCK, INNER_BLOCK_DOC, INNER_LINE_DOC, LINE_OPEN,
    OUTER_BLOCK_DOC, OUTER_LINE_DOC, PLAIN_BLOCK_PREFIX, PLAIN_LINE_PREFIX, SPACE,
};
use super::types::{Containment, Gap, Kind, Leaf, Offspring, Rootness, TokenBitWord, Typeness};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, ChildOrdinal, Diagnostic, ElementReads as _,
    ElementReadsService, FirstToken, Flag, NameText, Names as _, NamesService, NodeId, Offset,
    Position, Symbol, SymbolTable as _, SymbolTableService, Symbols, TOKEN, Tree,
};

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Other));

/// The kind of the element at `at`.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn kind(tree: &Tree<'_>, at: Position) -> Kind {
    kind_of(ElementReadsService.kind_at(tree.elements, at))
}

/// Where the element at `at` starts.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn start(tree: &Tree<'_>, at: Position) -> Offset {
    ElementReadsService.start_at(tree.elements, at)
}

/// Where the element at `at` ends.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn end(tree: &Tree<'_>, at: Position) -> Offset {
    ElementReadsService.end_at(tree.elements, at)
}

/// Whether the element at `at` is a token, a leaf, and not a node.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn is_token(tree: &Tree<'_>, at: Position) -> Leaf {
    if u16::from(ElementReadsService.flags_at(tree.elements, at)) & u16::from(TOKEN) == 0 {
        Leaf::Node
    } else {
        Leaf::Token
    }
}

/// Tests whether the written `FileTree` element at `at` was recorded as a token leaf in `token_bits`.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn is_token_bit(token_bits: &[TokenBitWord], at: Position) -> Leaf {
    let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
    let set = token_bits
        .get(idx / 64_usize)
        .is_some_and(|word| (word.0 & (1_u64 << (idx % 64_usize))) != 0_u64);
    if set { Leaf::Token } else { Leaf::Node }
}

/// The text of the token at `at`, as the name it was interned as.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn text(tree: &Tree<'_>, at: Position) -> Symbol {
    ElementReadsService.text_at(tree.elements, at)
}

/// The content of a comment without its line, block or documentation delimiters.
pub(crate) fn comment_text(tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> Symbol {
    let raw_text: &str = comment_source(tree, at).into();
    let inner = if raw_text.starts_with(PLAIN_LINE_PREFIX) {
        raw_text.strip_prefix(LINE_OPEN).unwrap_or(raw_text)
    } else if let Some(rest) = raw_text
        .strip_prefix(OUTER_LINE_DOC)
        .or_else(|| raw_text.strip_prefix(INNER_LINE_DOC))
    {
        rest
    } else if let Some(rest) = raw_text.strip_prefix(LINE_OPEN) {
        rest
    } else {
        let rest = if raw_text.starts_with(PLAIN_BLOCK_PREFIX) || raw_text == EMPTY_BLOCK {
            raw_text.strip_prefix(BLOCK_OPEN)
        } else {
            raw_text
                .strip_prefix(OUTER_BLOCK_DOC)
                .or_else(|| raw_text.strip_prefix(INNER_BLOCK_DOC))
                .or_else(|| raw_text.strip_prefix(BLOCK_OPEN))
        }
        .unwrap_or(raw_text);
        rest.strip_suffix(BLOCK_CLOSE).unwrap_or(rest)
    };
    interned(tree, symbols, NameText::from(inner))
}

/// The comment at `at` as the file writes it, delimiters included.
fn comment_source<'a>(tree: &Tree<'a>, at: Position) -> NameText<'a> {
    let from = usize::try_from(u32::from(start(tree, at))).unwrap_or(usize::MAX);
    let to = usize::try_from(u32::from(end(tree, at))).unwrap_or(usize::MAX);
    let source: &[u8] = tree.source.into();
    NameText::from(
        source
            .get(from..to)
            .map(|bytes| std::str::from_utf8(bytes).unwrap_or_default())
            .unwrap_or_default(),
    )
}

/// Whether the comment at `at` is documentation, as rustdoc reads it.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn documentation(tree: &Tree<'_>, at: Position) -> Flag {
    let raw_text: &str = comment_source(tree, at).into();
    let plain = raw_text.starts_with(PLAIN_LINE_PREFIX)
        || raw_text.starts_with(PLAIN_BLOCK_PREFIX)
        || raw_text == EMPTY_BLOCK;
    let documents = [
        OUTER_LINE_DOC,
        INNER_LINE_DOC,
        OUTER_BLOCK_DOC,
        INNER_BLOCK_DOC,
    ]
    .iter()
    .any(|prefix| raw_text.starts_with(prefix));
    if documents && !plain {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// The parent of the element at `at`; the root is its own.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn parent(tree: &Tree<'_>, at: Position) -> Position {
    ElementReadsService.parent_at(tree.elements, at)
}

/// The last element under the element at `at`.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn last_descendant(tree: &Tree<'_>, at: Position) -> Position {
    ElementReadsService.last_at(tree.elements, at)
}

/// Whether `at` is the root of the tree.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn is_root(tree: &Tree<'_>, at: Position) -> Rootness {
    if parent(tree, at) == at {
        Rootness::Root
    } else {
        Rootness::Inner
    }
}

/// The first child of the element at `of` that is of `wanted` kind.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn child(tree: &Tree<'_>, of: Position, wanted: Kind) -> Option<Position> {
    ElementReadsService
        .children(tree.elements, of)
        .find(|each| kind(tree, *each) == wanted)
}

/// The first child of the element at `of` that is a node.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn first_node(tree: &Tree<'_>, of: Position) -> Option<Position> {
    ElementReadsService
        .children(tree.elements, of)
        .find(|each| is_token(tree, *each) == Leaf::Node)
}

/// The first child of the element at `of` that is a node and not an attribute.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn first_body(tree: &Tree<'_>, of: Position) -> Option<Position> {
    ElementReadsService
        .children(tree.elements, of)
        .find(|each| {
            (is_token(tree, *each) == Leaf::Node) && kind(tree, *each) != Kind::Node(Node::Attr)
        })
}

/// The first node after the token of `marker` kind that is a child of `of`.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn node_after(tree: &Tree<'_>, of: Position, marker: Kind) -> Option<Position> {
    let mut after = false;
    for each in ElementReadsService.children(tree.elements, of) {
        if after && (is_token(tree, each) == Leaf::Node) {
            return Some(each);
        }
        after |= (is_token(tree, each) == Leaf::Token) && kind(tree, each) == marker;
    }
    None
}

/// The text of the name a `NAME` or `NAME_REF` node at `of` holds: its first token.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn name_text(tree: &Tree<'_>, of: Position) -> Option<Symbol> {
    ElementReadsService
        .children(tree.elements, of)
        .find(|each| is_token(tree, *each) == Leaf::Token)
        .map(|each| text(tree, each))
}

/// The ancestors of the element at `at`, nearest first, the root last; `at` itself is not one.
pub(crate) fn ancestors<'a>(
    tree: &'a Tree<'a>,
    at: Position,
) -> impl Iterator<Item = Position> + 'a {
    let mut next = at;
    std::iter::from_fn(move || {
        if is_root(tree, next) == Rootness::Root {
            return None;
        }
        next = parent(tree, next);
        Some(next)
    })
}

/// The name of the text between `from` and `to` of the file, which is not a token of its own.
pub(crate) fn written(tree: &Tree<'_>, symbols: &mut Symbols, from: Offset, to: Offset) -> Symbol {
    let source: &[u8] = tree.source.into();
    let bytes = source
        .get(
            usize::try_from(u32::from(from)).unwrap_or(usize::MAX)
                ..usize::try_from(u32::from(to)).unwrap_or(usize::MAX),
        )
        .unwrap_or(&[]);
    SymbolTableService.intern_derived(
        symbols,
        tree.source,
        NameText::from(std::str::from_utf8(bytes).unwrap_or_default()),
    )
}

/// Pushes the token at `at` onto the name being made.
pub(crate) fn push_token(tree: &Tree<'_>, symbols: &mut Symbols, at: Position, gap: &mut Gap) {
    if matches!(
        kind(tree, at),
        Kind::Token(Token::Whitespace | Token::Comment)
    ) {
        if *gap == Gap::Joined {
            *gap = Gap::Space;
        }
        return;
    }
    if *gap == Gap::Space {
        NamesService.push_text(symbols, NameText::from(SPACE));
    }
    *gap = Gap::Joined;
    NamesService.push_span(symbols, tree.source, start(tree, at), end(tree, at));
}

/// Pushes every token under `at` onto the name being made.
fn push_tokens(tree: &Tree<'_>, symbols: &mut Symbols, at: Position, gap: &mut Gap) {
    for each in ElementReadsService.children(tree.elements, at) {
        if is_token(tree, each) == Leaf::Node {
            push_tokens(tree, symbols, each, gap);
        } else {
            push_token(tree, symbols, each, gap);
        }
    }
}

/// The name of the text of the element at `at` as written, collapsing trivia to single spaces.
pub(crate) fn collapsed(tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> Symbol {
    let begun = NamesService.begin_name(symbols);
    push_tokens(tree, symbols, at, &mut Gap::Start);
    NamesService.end_name(symbols, tree.source, begun)
}

/// Whether an ancestor of the element at `at` is of `wanted` kind.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn is_inside(tree: &Tree<'_>, at: Position, wanted: Kind) -> Containment {
    if ancestors(tree, at).any(|each| kind(tree, each) == wanted) {
        Containment::Inside
    } else {
        Containment::Outside
    }
}

/// Whether the element at `at` has a child of `wanted` kind.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn has_child(tree: &Tree<'_>, at: Position, wanted: Kind) -> Offspring {
    if child(tree, at, wanted).is_some() {
        Offspring::Has
    } else {
        Offspring::Lacks
    }
}

/// The name a `NAME` child of the element at `at` holds: its first token.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn named(tree: &Tree<'_>, at: Position) -> Option<Symbol> {
    match ElementReadsService
        .first_token_text(tree.elements, child(tree, at, Kind::Node(Node::Name))?)
    {
        FirstToken::Text(symbol) => Some(symbol),
        FirstToken::NoToken => None,
    }
}

/// The name `text` as a name made after the file was read.
pub(crate) fn interned(tree: &Tree<'_>, symbols: &mut Symbols, text: NameText<'_>) -> Symbol {
    SymbolTableService.intern_derived(symbols, tree.source, text)
}

/// The place of the `number`-th parser diagnostic as a node id of the file.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn diagnostic_id(tree: &Tree<'_>, number: ChildOrdinal) -> NodeId {
    CellsService.diagnostic_id(tree.file, number)
}

/// What the parser said at one place, as a name.
pub(crate) fn diagnostic_message(
    tree: &Tree<'_>,
    symbols: &mut Symbols,
    diagnostic: &Diagnostic<'_>,
) -> Symbol {
    interned(tree, symbols, diagnostic.message)
}

/// Where the parser said it.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn diagnostic_span(diagnostic: &Diagnostic<'_>) -> ByteSpan {
    ByteSpan {
        start: diagnostic.start,
        end: diagnostic.end,
    }
}

/// Whether the element at `at` is a type.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn is_type(tree: &Tree<'_>, at: Position) -> Typeness {
    if matches!(
        kind(tree, at),
        Kind::Node(
            Node::ArrayType
                | Node::DynTraitType
                | Node::FnPtrType
                | Node::ForType
                | Node::ImplTraitType
                | Node::InferType
                | Node::MacroType
                | Node::NeverType
                | Node::ParenType
                | Node::PathType
                | Node::PatternType
                | Node::PtrType
                | Node::RefType
                | Node::SliceType
                | Node::TupleType
        )
    ) {
        Typeness::Type
    } else {
        Typeness::NotType
    }
}
