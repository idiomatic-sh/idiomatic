//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no ports. It maps a kind to the number the
//! element table holds and back, says its name, and moves about a file's syntax tree: a position is an element of the table; its kind
//! is the language's own.

use super::types::{
    Kind, Leaf, Rootness, SiblingOrder, Spelled, Text, kind_bits, kind_name, kind_of, kinds,
};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::literals::interface::Literals as _;
use crate::domain::literals::service::LiteralsService;
use crate::domain::literals::types::{Unquoted, Written};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, Cells as _, CellsService, NameText, NodeId, Offset, Position};

ryo_language::kinds!(@names pub(crate));

/// The kind of the element at `at`.
#[must_use = "returns the Go syntax kind of the tree element"]
pub(crate) fn kind(tree: &WalkedTree<'_>, at: Position) -> Kind {
    kind_of(ryo_language::Element::from((tree.table, at)).kind)
}

/// Whether the element at `at` is a token, a leaf, and not a node: the tokens are numbered after the nodes.
#[must_use = "returns whether the tree element is a token or a node"]
pub(crate) fn is_token(tree: &WalkedTree<'_>, at: Position) -> Leaf {
    let pos = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
    if pos >= usize::from(ryo_language::FileSummary::from(tree.table).nodes) {
        Leaf::Token
    } else {
        Leaf::Node
    }
}

/// The parent of the element at `at`; the root is its own.
#[must_use = "returns the parent position of the tree element"]
pub(crate) fn parent(tree: &WalkedTree<'_>, at: Position) -> Position {
    ryo_language::Element::from((tree.table, at)).parent
}

/// Whether `at` is the root of the tree.
#[must_use = "returns whether the tree element is the root"]
pub(crate) fn is_root(tree: &WalkedTree<'_>, at: Position) -> Rootness {
    if parent(tree, at) == at {
        Rootness::Root
    } else {
        Rootness::Inner
    }
}

/// The elements directly under `at`, in order.
pub(crate) fn children<'f>(
    tree: &WalkedTree<'f>,
    at: Position,
) -> impl Iterator<Item = Position> + use<'f> {
    let table = tree.table;
    ryo_language::Element::from((table, at))
        .children
        .iter()
        .copied()
}

/// The nodes under the element at `at`, in order: its children that are no token.
pub(crate) fn nodes<'f>(
    tree: &WalkedTree<'f>,
    at: Position,
) -> impl Iterator<Item = Position> + use<'f> {
    let tree = *tree;
    children(&tree, at).filter(move |each| is_token(&tree, *each) == Leaf::Node)
}

/// The elements above the element at `at`, nearest first, up to and including the root.
pub(crate) fn ancestors<'f>(
    tree: &WalkedTree<'f>,
    at: Position,
) -> impl Iterator<Item = Position> + use<'f> {
    let tree = *tree;
    let mut next = (is_root(&tree, at) == Rootness::Inner).then(|| parent(&tree, at));
    std::iter::from_fn(move || {
        let current = next?;
        next = (is_root(&tree, current) == Rootness::Inner).then(|| parent(&tree, current));
        Some(current)
    })
}

/// The tokens under the element at `at`, in order: its children that are tokens, comments among them.
pub(crate) fn tokens<'f>(
    tree: &WalkedTree<'f>,
    at: Position,
) -> impl Iterator<Item = Spelled> + use<'f> {
    let tree = *tree;
    children(&tree, at).filter_map(move |each| match kind(&tree, each) {
        Kind::Token(token) => Some(Spelled { at: each, token }),
        Kind::Node(_) | Kind::Extra(_) => None,
    })
}

/// The first token under the element at `at` that is `wanted`.
#[must_use = "returns the first matching token child if present"]
pub(crate) fn token(tree: &WalkedTree<'_>, at: Position, wanted: Token) -> Option<Position> {
    tokens(tree, at)
        .find(|each| each.token == wanted)
        .map(|each| each.at)
}

/// The first child of the element at `at` whose kind is `wanted`.
#[must_use = "returns the first matching child element if present"]
pub(crate) fn child(tree: &WalkedTree<'_>, at: Position, wanted: Kind) -> Option<Position> {
    let wanted = kind_bits(wanted);
    children(tree, at).find(|each| ryo_language::Element::from((tree.table, *each)).kind == wanted)
}

/// The text the element at `at` spans, as it is written in the file.
#[must_use = "returns the source slice written for the tree element"]
pub(crate) fn written<'f>(tree: &WalkedTree<'f>, at: Position) -> Text<'f> {
    let span = ryo_language::Element::from((tree.table, at)).span;
    Text(<&str>::from(tree.source.row_text(span.start, span.end)))
}

/// The start of the element at `at`.
#[must_use = "returns the starting byte offset of the tree element"]
pub(crate) fn start_at(tree: &WalkedTree<'_>, at: Position) -> Offset {
    ryo_language::Element::from((tree.table, at)).span.start
}

/// The end of the element at `at`.
#[must_use = "returns the ending byte offset of the tree element"]
pub(crate) fn end_at(tree: &WalkedTree<'_>, at: Position) -> Offset {
    ryo_language::Element::from((tree.table, at)).span.end
}

/// The text the string token at `at` stands for, read from its written text; nothing for a token that is no string or a string that is
/// no text.
#[must_use = "returns the decoded Go string literal if valid UTF-8"]
pub(crate) fn decoded_at<'f>(tree: &WalkedTree<'f>, at: Position) -> Option<Unquoted<'f>> {
    if kind(tree, at) != Kind::Token(Token::String) {
        return None;
    }
    LiteralsService.unquoted(Written(written(tree, at).0))
}

/// The text of the first token among the children of the element at `of`: the name a node that holds one holds.
pub(crate) fn first_token_text<'f>(tree: &WalkedTree<'f>, of: Position) -> Option<NameText<'f>> {
    children(tree, of)
        .find(|each| is_token(tree, *each) == Leaf::Token)
        .map(|each| NameText::from(written(tree, each).0))
}

/// The element `at` as a row's node cell.
#[must_use = "returns the encoded node cell for the tree element"]
pub(crate) fn node_cell(tree: &WalkedTree<'_>, at: Position) -> NodeId {
    CellsService.node_id(tree.file, at)
}

/// Where an element is, as a row's span.
#[must_use = "returns the byte span of the tree element"]
pub(crate) fn span_of(tree: &WalkedTree<'_>, at: Position) -> ByteSpan {
    let span = ryo_language::Element::from((tree.table, at)).span;
    ByteSpan {
        start: span.start,
        end: span.end,
    }
}

/// Whether the element `first` comes before its sibling `second`: the tokens are numbered after the nodes, so two siblings are told
/// by their places among the children of their parent.
#[must_use = "returns whether first precedes second among siblings"]
pub(crate) fn before(tree: &WalkedTree<'_>, first: Position, second: Position) -> SiblingOrder {
    if u32::from(ryo_language::Element::from((tree.table, first)).ordinal)
        < u32::from(ryo_language::Element::from((tree.table, second)).ordinal)
    {
        SiblingOrder::Before
    } else {
        SiblingOrder::NotBefore
    }
}

use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::{ByteSlice, FileColumns, FileId, Instruments};
/// Builds the ordered names under the registering worker's instruments.
#[derive(Clone)]
pub(super) struct SyntaxService<I, C, Q, K> {
    /// Encoder selected for this provider.
    cells: C,
    /// Field vocabulary from the selected classifier.
    fields: K,
    /// Resolves the element form in the published file.
    lookup: Q,
    /// Measures collection of the kind names.
    instruments: I,
}

impl<
    K: Fn() -> ryo_language::FieldNames,
    Q: ryo_language::TreeLookup,
    I: Instruments,
    C: ryo_language::Cells,
> SyntaxService<I, C, Q, K>
{
    /// Bind the registering worker.
    pub(super) const fn new(instruments: I, cells: C, lookup: Q, fields: K) -> Self {
        Self {
            cells,
            fields,
            lookup,
            instruments,
        }
    }
}

impl<
    K: Fn() -> ryo_language::FieldNames,
    Q: ryo_language::TreeLookup,
    I: Instruments,
    C: ryo_language::Cells,
> SyntaxServicePort for SyntaxService<I, C, Q, K>
{
    fn node(&self, file: FileId, at: Position) -> NodeId {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.node)
            )
            .into(),
            || self.cells.node_id(file, at),
        )
    }

    fn kind(&self, table: &FileColumns, at: Position) -> NameText<'static> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.kind)
            )
            .into(),
            || kind_name(kind_of(ryo_language::Element::from((table, at)).kind)),
        )
    }

    fn token_text<'a>(
        &self,
        table: &FileColumns,
        source: ByteSlice<'a>,
        at: Position,
    ) -> ByteSlice<'a> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.token_text)
            )
            .into(),
            || {
                if self.lookup.form_of(table, at) != ryo_language::ElementForm::Token {
                    return ByteSlice::default();
                }
                let span = ryo_language::Element::from((table, at)).span;
                let (Ok(from), Ok(to)) = (
                    usize::try_from(u32::from(span.start)),
                    usize::try_from(u32::from(span.end)),
                ) else {
                    return ByteSlice::default();
                };
                let bytes = <&[u8]>::from(source);
                ByteSlice::from(bytes.get(from..to).unwrap_or_default())
            },
        )
    }

    fn vocabulary(&self) -> ryo_language::WalkVocabulary {
        ryo_language::WalkVocabulary {
            kinds: kind_names(&self.instruments),
            fields: (self.fields)(),
            fixed: ryo_language::FixedNames(Vec::new()),
        }
    }
}
