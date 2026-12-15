//! Rust syntax vocabulary and tree navigation.
use super::constants::SPACE;
use super::types::{self, Containment, Gap, Kind, Leaf, Offspring, Rootness, Typeness};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{
    ElementReads as _, ElementReadsService, NameText, Names as _, NamesService, Offset, Position,
    Symbol, SymbolTable as _, SymbolTableService, Symbols, Tree,
};

ryo_language::kinds!(@names pub(crate), types);

/// The kind of the element at `at`.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn kind(tree: &Tree<'_>, at: Position) -> Kind {
    types::kind_of(ElementReadsService.kind_at(tree.elements, at))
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
    Leaf::from(ElementReadsService.flags_at(tree.elements, at))
}

/// The text of the token at `at`, as the name it was interned as.
#[must_use = "discarding the returned value drops computed data"]
fn text(tree: &Tree<'_>, at: Position) -> Symbol {
    ElementReadsService.text_at(tree.elements, at)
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
    SymbolTableService.intern_derived(symbols, tree.source, tree.source.row_text(from, to))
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

/// Stage the spelling at `at` for the caller to finish, collapsing trivia to single spaces.
pub(crate) fn stage_collapsed(
    tree: &Tree<'_>,
    symbols: &mut Symbols,
    at: Position,
) -> ryo_language::NameStart {
    let begun = NamesService.begin_name(symbols);
    push_tokens(tree, symbols, at, &mut Gap::Start);
    begun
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

/// The name `text` as a name made after the file was read.
pub(crate) fn interned(tree: &Tree<'_>, symbols: &mut Symbols, text: NameText<'_>) -> Symbol {
    SymbolTableService.intern_derived(symbols, tree.source, text)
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

use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::{ByteSlice, FileColumns, FileId, Instruments, NodeId};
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
            || {
                types::kind_name(types::kind_of(
                    ryo_language::Element::from((table, at)).kind,
                ))
            },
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
