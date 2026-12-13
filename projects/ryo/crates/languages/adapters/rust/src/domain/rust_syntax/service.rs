//! Worker-bound Rust syntax traversal, spelling and diagnostics.

use super::interface::RustSyntax;
use crate::domain::model::interface::Model;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    BLOCK_CLOSE, BLOCK_OPEN, EMPTY_BLOCK, INNER_BLOCK_DOC, INNER_LINE_DOC, LINE_OPEN,
    OUTER_BLOCK_DOC, OUTER_LINE_DOC, PLAIN_BLOCK_PREFIX, PLAIN_LINE_PREFIX, SPACE,
};
use crate::domain::syntax::interface::Syntax;

use super::types::SyntaxReaders;
use crate::domain::syntax::types::{Containment, Gap, Kind, Leaf, Offspring, Rootness, Typeness};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Cells, ChildOrdinal, Diagnostic, ElementReads, Flag, NameText, Names, NodeId, Offset,
    Position, Symbol, SymbolTable, Symbols, Tree,
};

/// Syntax collaborators chosen together by the Rust provider.
#[derive(Debug, Clone)]
pub(crate) struct RustSyntaxService<E, N, T, C, I, P, G, M> {
    /// Preorder table access.
    elements: E,
    /// Name assembly.
    names: N,
    /// Interning of derived symbols.
    symbols: T,
    /// Diagnostic identities.
    cells: C,
    /// Measured lookups over the selected traversal.
    readers: SyntaxReaders<P, G, M>,
    /// Grammar vocabulary measurements.
    instruments: I,
}
impl<
    E: ElementReads,
    N: Names,
    T: SymbolTable,
    C: Cells,
    I: ryo_language::Instruments,
    P: ryo_language::FirstTokens,
    G: Syntax,
    M: Model,
> RustSyntaxService<E, N, T, C, I, P, G, M>
{
    /// Bind syntax operations for this worker.
    #[must_use = "retain the bound syntax reader"]
    pub(crate) const fn new(
        elements: E,
        names: N,
        symbols: T,
        cells: C,
        instruments: I,
        readers: SyntaxReaders<P, G, M>,
    ) -> Self {
        Self {
            elements,
            names,
            symbols,
            cells,
            readers,
            instruments,
        }
    }
    /// The comment at `at` as the file writes it, delimiters included.
    fn comment_source<'a>(&self, tree: &Tree<'a>, at: Position) -> NameText<'a> {
        tree.source
            .row_text(self.start(tree, at), self.end(tree, at))
    }
    /// Pushes every token under `at` onto the name being made.
    fn push_tokens(&self, tree: &Tree<'_>, symbols: &mut Symbols, at: Position, gap: &mut Gap) {
        for each in self.elements.children(tree.elements, at) {
            if self.is_token(tree, each) == Leaf::Node {
                self.push_tokens(tree, symbols, each, gap);
            } else {
                self.push_token(tree, symbols, each, gap);
            }
        }
    }
}
impl<
    E: ElementReads,
    N: Names,
    T: SymbolTable,
    C: Cells,
    I: ryo_language::Instruments,
    P: ryo_language::FirstTokens,
    G: Syntax,
    M: Model,
> RustSyntax for RustSyntaxService<E, N, T, C, I, P, G, M>
{
    fn elements(&self) -> &impl ElementReads {
        &self.elements
    }
    fn symbol_text<'a>(
        &self,
        symbols: &'a Symbols,
        source: ryo_language::ByteSlice<'a>,
        symbol: Symbol,
    ) -> ryo_language::SymbolText<'a> {
        self.symbols.text_of(symbols, source, symbol)
    }
    fn clear_symbols(&self, symbols: &mut Symbols) {
        self.symbols.clear_symbols(symbols);
    }
    fn clear_indexes(&self, indexes: &mut crate::domain::model::types::ReadIndexes) {
        self.readers.model.clear(indexes);
    }
    fn line_starts<'a>(
        &self,
        source: ryo_language::ByteSlice<'_>,
        indexes: &'a mut crate::domain::model::types::ReadIndexes,
    ) -> &'a [Offset] {
        self.readers.model.line_starts(source, indexes)
    }
    fn first_token_text(&self, tree: &Tree<'_>, at: Position) -> ryo_language::FirstToken {
        self.readers.tokens.first_token_text(tree.elements, at)
    }
    fn to_bits(&self, value: ryo_language::Value) -> ryo_language::CellWord {
        self.cells.to_bits(value)
    }
    fn kind_bits(&self, kind: Kind) -> ryo_language::KindBits {
        self.readers.grammar.bits(kind)
    }
    fn kind_of(&self, bits: ryo_language::KindBits) -> Kind {
        self.readers.grammar.kind(bits)
    }
    // This inclusive span measures the reader request. The generated kind_names span
    // measures grammar collection within it and preserves the original replay point.
    fn kind_names(&self) -> ryo_language::WalkKinds {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RustSyntaxService.kind_names)
            )));
        let vocabulary = self.readers.grammar.names();
        self.instruments.leave(start, &[]);
        vocabulary
    }
    fn kind(&self, tree: &Tree<'_>, at: Position) -> Kind {
        self.kind_of(self.elements.kind_at(tree.elements, at))
    }

    fn start(&self, tree: &Tree<'_>, at: Position) -> Offset {
        self.elements.start_at(tree.elements, at)
    }

    fn end(&self, tree: &Tree<'_>, at: Position) -> Offset {
        self.elements.end_at(tree.elements, at)
    }

    fn is_token(&self, tree: &Tree<'_>, at: Position) -> Leaf {
        Leaf::from(self.elements.flags_at(tree.elements, at))
    }

    fn text(&self, tree: &Tree<'_>, at: Position) -> Symbol {
        self.elements.text_at(tree.elements, at)
    }

    fn comment_text(&self, tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> Symbol {
        let raw_text: &str = self.comment_source(tree, at).into();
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
        self.interned(tree, symbols, NameText::from(inner))
    }

    fn documentation(&self, tree: &Tree<'_>, at: Position) -> Flag {
        let raw_text: &str = self.comment_source(tree, at).into();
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

    fn parent(&self, tree: &Tree<'_>, at: Position) -> Position {
        self.elements.parent_at(tree.elements, at)
    }

    fn last_descendant(&self, tree: &Tree<'_>, at: Position) -> Position {
        self.elements.last_at(tree.elements, at)
    }

    fn is_root(&self, tree: &Tree<'_>, at: Position) -> Rootness {
        if self.parent(tree, at) == at {
            Rootness::Root
        } else {
            Rootness::Inner
        }
    }

    fn child(&self, tree: &Tree<'_>, of: Position, wanted: Kind) -> Option<Position> {
        self.elements
            .children(tree.elements, of)
            .find(|each| self.kind(tree, *each) == wanted)
    }

    fn first_node(&self, tree: &Tree<'_>, of: Position) -> Option<Position> {
        self.elements
            .children(tree.elements, of)
            .find(|each| self.is_token(tree, *each) == Leaf::Node)
    }

    fn first_body(&self, tree: &Tree<'_>, of: Position) -> Option<Position> {
        self.elements.children(tree.elements, of).find(|each| {
            (self.is_token(tree, *each) == Leaf::Node)
                && self.kind(tree, *each) != Kind::Node(Node::Attr)
        })
    }

    fn node_after(&self, tree: &Tree<'_>, of: Position, marker: Kind) -> Option<Position> {
        let mut after = false;
        for each in self.elements.children(tree.elements, of) {
            if after && (self.is_token(tree, each) == Leaf::Node) {
                return Some(each);
            }
            after |= (self.is_token(tree, each) == Leaf::Token) && self.kind(tree, each) == marker;
        }
        None
    }

    fn name_text(&self, tree: &Tree<'_>, of: Position) -> Option<Symbol> {
        self.elements
            .children(tree.elements, of)
            .find(|each| self.is_token(tree, *each) == Leaf::Token)
            .map(|each| self.text(tree, each))
    }

    fn ancestors<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        // A preorder position has at most as many ancestors as it has predecessors.
        (0..u32::from(at)).scan(at, move |next, _| {
            let parent = self.parent(tree, *next);
            if parent == *next {
                return None;
            }
            *next = parent;
            Some(parent)
        })
    }

    fn written(&self, tree: &Tree<'_>, symbols: &mut Symbols, from: Offset, to: Offset) -> Symbol {
        self.symbols
            .intern_derived(symbols, tree.source, tree.source.row_text(from, to))
    }

    fn push_token(&self, tree: &Tree<'_>, symbols: &mut Symbols, at: Position, gap: &mut Gap) {
        if matches!(
            self.kind(tree, at),
            Kind::Token(Token::Whitespace | Token::Comment)
        ) {
            if *gap == Gap::Joined {
                *gap = Gap::Space;
            }
            return;
        }
        if *gap == Gap::Space {
            self.names.push_text(symbols, NameText::from(SPACE));
        }
        *gap = Gap::Joined;
        self.names.push_span(
            symbols,
            tree.source,
            self.start(tree, at),
            self.end(tree, at),
        );
    }

    fn stage_collapsed(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        at: Position,
    ) -> ryo_language::NameStart {
        let begun = self.names.begin_name(symbols);
        self.push_tokens(tree, symbols, at, &mut Gap::Start);
        begun
    }

    fn is_inside(&self, tree: &Tree<'_>, at: Position, wanted: Kind) -> Containment {
        if self
            .ancestors(tree, at)
            .any(|each| self.kind(tree, each) == wanted)
        {
            Containment::Inside
        } else {
            Containment::Outside
        }
    }

    fn has_child(&self, tree: &Tree<'_>, at: Position, wanted: Kind) -> Offspring {
        if self.child(tree, at, wanted).is_some() {
            Offspring::Has
        } else {
            Offspring::Lacks
        }
    }

    fn interned(&self, tree: &Tree<'_>, symbols: &mut Symbols, text: NameText<'_>) -> Symbol {
        self.symbols.intern_derived(symbols, tree.source, text)
    }

    fn node_id(&self, tree: &Tree<'_>, at: Position) -> NodeId {
        self.cells.node_id(tree.file, at)
    }

    fn diagnostic_id(&self, tree: &Tree<'_>, number: ChildOrdinal) -> NodeId {
        self.cells.diagnostic_id(tree.file, number)
    }

    fn diagnostic_message(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        diagnostic: &Diagnostic<'_>,
    ) -> Symbol {
        self.interned(tree, symbols, diagnostic.message)
    }

    fn diagnostic_span(&self, diagnostic: &Diagnostic<'_>) -> ByteSpan {
        ByteSpan {
            start: diagnostic.start,
            end: diagnostic.end,
        }
    }

    fn is_type(&self, tree: &Tree<'_>, at: Position) -> Typeness {
        if matches!(
            self.kind(tree, at),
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
}
