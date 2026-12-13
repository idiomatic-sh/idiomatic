//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no ports. It maps a kind to the number the
//! element table holds and back, says its name, and moves about a file's syntax tree: a position is an element of the table; its kind
//! is the language's own.

use super::types::{Kind, Leaf, Rootness, SiblingOrder, Spelled, Text};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::literals::interface::Literals as _;
use crate::domain::literals::service::LiteralsService;
use crate::domain::literals::types::{Unquoted, Written};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Intern as _, NameText, NodeId, Offset, Position, Symbol,
    TextBytes, TreeRead as _,
};

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::Illegal));

/// The kind of the element at `at`.
#[must_use = "returns the Go syntax kind of the tree element"]
pub(crate) fn kind(tree: &WalkedTree<'_, impl ryo_language::Instruments>, at: Position) -> Kind {
    kind_of(tree.table.kind_of(at))
}

/// Whether the element at `at` is a token, a leaf, and not a node: the tokens are numbered after the nodes.
#[must_use = "returns whether the tree element is a token or a node"]
pub(crate) fn is_token(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Leaf {
    let pos = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
    if pos >= usize::from(tree.table.node_count()) {
        Leaf::Token
    } else {
        Leaf::Node
    }
}

/// The parent of the element at `at`; the root is its own.
#[must_use = "returns the parent position of the tree element"]
pub(crate) fn parent(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Position {
    tree.table.parent_of(at)
}

/// Whether `at` is the root of the tree.
#[must_use = "returns whether the tree element is the root"]
pub(crate) fn is_root(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Rootness {
    if parent(tree, at) == at {
        Rootness::Root
    } else {
        Rootness::Inner
    }
}

/// The elements directly under `at`, in order.
pub(crate) fn children<'f, K>(
    tree: &WalkedTree<'f, K>,
    at: Position,
) -> impl Iterator<Item = Position> + use<'f, K>
where
    K: ryo_language::Instruments,
{
    let table = tree.table;
    table.children_of(at).iter().copied()
}

/// The nodes under the element at `at`, in order: its children that are no token.
pub(crate) fn nodes<'f, K>(
    tree: &WalkedTree<'f, K>,
    at: Position,
) -> impl Iterator<Item = Position> + use<'f, K>
where
    K: ryo_language::Instruments,
{
    let tree = *tree;
    children(&tree, at).filter(move |each| is_token(&tree, *each) == Leaf::Node)
}

/// The elements above the element at `at`, nearest first, up to and including the root.
pub(crate) fn ancestors<'f, K>(
    tree: &WalkedTree<'f, K>,
    at: Position,
) -> impl Iterator<Item = Position> + use<'f, K>
where
    K: ryo_language::Instruments,
{
    let tree = *tree;
    let mut next = (is_root(&tree, at) == Rootness::Inner).then(|| parent(&tree, at));
    std::iter::from_fn(move || {
        let current = next?;
        next = (is_root(&tree, current) == Rootness::Inner).then(|| parent(&tree, current));
        Some(current)
    })
}

/// The tokens under the element at `at`, in order: its children that are tokens, comments among them.
pub(crate) fn tokens<'f, K>(
    tree: &WalkedTree<'f, K>,
    at: Position,
) -> impl Iterator<Item = Spelled> + use<'f, K>
where
    K: ryo_language::Instruments,
{
    let tree = *tree;
    children(&tree, at).filter_map(move |each| match kind(&tree, each) {
        Kind::Token(token) => Some(Spelled { at: each, token }),
        Kind::Node(_) | Kind::Extra(_) => None,
    })
}

/// The first token under the element at `at` that is `wanted`.
#[must_use = "returns the first matching token child if present"]
pub(crate) fn token(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
    wanted: Token,
) -> Option<Position> {
    tokens(tree, at)
        .find(|each| each.token == wanted)
        .map(|each| each.at)
}

/// The first child of the element at `at` whose kind is `wanted`.
#[must_use = "returns the first matching child element if present"]
pub(crate) fn child(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
    wanted: Kind,
) -> Option<Position> {
    let wanted = kind_bits(wanted);
    children(tree, at).find(|each| tree.table.kind_of(*each) == wanted)
}

/// The text the element at `at` spans, as it is written in the file.
#[must_use = "returns the source slice written for the tree element"]
pub(crate) fn written<'f>(
    tree: &WalkedTree<'f, impl ryo_language::Instruments>,
    at: Position,
) -> Text<'f> {
    let span = tree.table.span_of(at);
    Text(<&str>::from(tree.source.row_text(span.start, span.end)))
}

/// The start of the element at `at`.
#[must_use = "returns the starting byte offset of the tree element"]
pub(crate) fn start_at(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Offset {
    tree.table.span_of(at).start
}

/// The end of the element at `at`.
#[must_use = "returns the ending byte offset of the tree element"]
pub(crate) fn end_at(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Offset {
    tree.table.span_of(at).end
}

/// The text the string token at `at` stands for, read from its written text; nothing for a token that is no string or a string that is
/// no text.
#[must_use = "returns the decoded Go string literal if valid UTF-8"]
pub(crate) fn decoded_at<'f>(
    tree: &WalkedTree<'f, impl ryo_language::Instruments>,
    at: Position,
) -> Option<Unquoted<'f>> {
    if kind(tree, at) != Kind::Token(Token::String) {
        return None;
    }
    LiteralsService.unquoted(Written(written(tree, at).0))
}

/// A text as a name of the file.
pub(crate) fn word(
    words: &WalkWords<'_, impl ryo_language::Instruments>,
    text: NameText<'_>,
) -> Symbol {
    let raw: &str = text.into();
    let text_id = words
        .dictionary
        .borrow_mut()
        .intern(TextBytes::from(raw.as_bytes()));
    Symbol::from(u32::from(text_id))
}

/// The text the element at `at` spans, as a name.
pub(crate) fn spanned(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    words: &WalkWords<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Symbol {
    word(words, NameText::from(written(tree, at).0))
}

/// The text of the first token among the children of the element at `of`: the name a node that holds one holds.
pub(crate) fn first_token_text(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    words: &WalkWords<'_, impl ryo_language::Instruments>,
    of: Position,
) -> Option<Symbol> {
    children(tree, of)
        .find(|each| is_token(tree, *each) == Leaf::Token)
        .map(|each| word(words, NameText::from(written(tree, each).0)))
}

/// The element `at` as a row's node cell.
#[must_use = "returns the encoded node cell for the tree element"]
pub(crate) fn node_cell(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
) -> NodeId {
    CellsService.node_id(tree.file, at)
}

/// Where an element is, as a row's span.
#[must_use = "returns the byte span of the tree element"]
pub(crate) fn span_of(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
) -> ByteSpan {
    let span = tree.table.span_of(at);
    ByteSpan {
        start: span.start,
        end: span.end,
    }
}

/// Whether the element `first` comes before its sibling `second`: the tokens are numbered after the nodes, so two siblings are told
/// by their places among the children of their parent.
#[must_use = "returns whether first precedes second among siblings"]
pub(crate) fn before(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    first: Position,
    second: Position,
) -> SiblingOrder {
    if u32::from(tree.table.ordinal_of(first)) < u32::from(tree.table.ordinal_of(second)) {
        SiblingOrder::Before
    } else {
        SiblingOrder::NotBefore
    }
}
