//! Traverse a parsed file using the worker’s selected readers.
use super::interface::NavigationServicePort;
use super::types::FoundPosition;
use super::types::FoundSymbol;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::SPACE;
use crate::domain::syntax::types;
use crate::domain::syntax::types::Containment;
use crate::domain::syntax::types::Gap;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Leaf;
use crate::domain::syntax::types::Offspring;
use crate::domain::syntax::types::Rootness;
use crate::domain::syntax::types::Typeness;
use crate::domain::tokens::types::Token;
use ryo_language::author::concepts::symbol_table::types::SymbolText;

use ryo_language::Instruments;
use ryo_language::NameText;

use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::Symbol;

use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::names::interface::NamesServicePort;
use ryo_language::author::concepts::names::types::NameStart;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;

/// Per-worker syntax and spelling policies.
#[derive(Clone)]
pub(super) struct NavigationService<I, E, N, S> {
    /// Worker recorder.
    instruments: I,
    /// Syntax table access.
    elements: E,
    /// Composite spellings.
    names: N,
    /// Derived names.
    table: S,
}
impl<I: Instruments, E: ElementReadsServicePort, N: NamesServicePort, S: SymbolTableServicePort>
    NavigationService<I, E, N, S>
{
    /// Bind navigation once per worker.
    pub(super) const fn new(instruments: I, elements: E, names: N, table: S) -> Self {
        Self {
            instruments,
            elements,
            names,
            table,
        }
    }
    /// The text of the token at `at`, as the name it was interned as.
    fn text(&self, tree: &Tree<'_>, at: Position) -> Symbol {
        self.elements.text_at(tree.elements, at)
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
impl<I: Instruments, E: ElementReadsServicePort, N: NamesServicePort, S: SymbolTableServicePort>
    NavigationServicePort for NavigationService<I, E, N, S>
{
    fn kind(&self, tree: &Tree<'_>, at: Position) -> Kind {
        types::kind_of(self.elements.kind_at(tree.elements, at))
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

    fn child(&self, tree: &Tree<'_>, of: Position, wanted: Kind) -> FoundPosition {
        FoundPosition::from(
            self.elements
                .children(tree.elements, of)
                .find(|each| self.kind(tree, *each) == wanted),
        )
    }

    fn first_node(&self, tree: &Tree<'_>, of: Position) -> FoundPosition {
        FoundPosition::from(
            self.elements
                .children(tree.elements, of)
                .find(|each| self.is_token(tree, *each) == Leaf::Node),
        )
    }

    fn first_body(&self, tree: &Tree<'_>, of: Position) -> FoundPosition {
        FoundPosition::from(self.elements.children(tree.elements, of).find(|each| {
            (self.is_token(tree, *each) == Leaf::Node)
                && self.kind(tree, *each) != Kind::Node(Node::Attr)
        }))
    }

    fn node_after(&self, tree: &Tree<'_>, of: Position, marker: Kind) -> FoundPosition {
        let mut after = false;
        for each in self.elements.children(tree.elements, of) {
            if after && (self.is_token(tree, each) == Leaf::Node) {
                return FoundPosition::Found(each);
            }
            after |= (self.is_token(tree, each) == Leaf::Token) && self.kind(tree, each) == marker;
        }
        FoundPosition::Absent
    }

    fn name_text(&self, tree: &Tree<'_>, of: Position) -> FoundSymbol {
        FoundSymbol::from(
            self.elements
                .children(tree.elements, of)
                .find(|each| self.is_token(tree, *each) == Leaf::Token)
                .map(|each| self.text(tree, each)),
        )
    }

    fn ancestors<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let mut next = at;
        (0..u32::from(at)).map_while(move |_| {
            if self.is_root(tree, next) == Rootness::Root {
                return None;
            }
            next = self.parent(tree, next);
            Some(next)
        })
    }

    fn written(&self, tree: &Tree<'_>, symbols: &mut Symbols, from: Offset, to: Offset) -> Symbol {
        self.table.intern_derived(
            symbols,
            tree.source,
            NameText::from(SymbolText::from((tree.source, from, to))),
        )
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

    fn stage_collapsed(&self, tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> NameStart {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(NavigationService.stage_collapsed)
            )
            .into(),
            || {
                let begun = self.names.begin_name(symbols);
                self.push_tokens(tree, symbols, at, &mut Gap::Start);
                begun
            },
        )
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
        match self.child(tree, at, wanted) {
            FoundPosition::Found(_) => Offspring::Has,
            FoundPosition::Absent => Offspring::Lacks,
        }
    }

    fn interned(&self, tree: &Tree<'_>, symbols: &mut Symbols, text: NameText<'_>) -> Symbol {
        self.table.intern_derived(symbols, tree.source, text)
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
