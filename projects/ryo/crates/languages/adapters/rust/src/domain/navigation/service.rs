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
use ryo_language::{ByteSpan, Element};

use ryo_language::Instruments;
use ryo_language::NameText;

use crate::domain::spelling::types::RustSpelling;
use ryo_language::Offset;
use ryo_language::Position;

use crate::domain::file_view::types::RustTree;
use crate::domain::rust_columns::interface::RustColumnsServicePort;
use crate::domain::spelling::interface::SpellingServicePort;
use crate::domain::spelling::types::Names as NameBuffer;
use crate::domain::spelling::types::RustNameStart;

/// Per-worker syntax and spelling policies.
#[derive(Clone)]
pub(super) struct NavigationService<I, E, N> {
    /// Worker recorder.
    instruments: I,
    /// Syntax table access.
    elements: E,
    /// Composite spellings.
    names: N,
}
impl<I: Instruments, E: RustColumnsServicePort, N: SpellingServicePort> NavigationService<I, E, N> {
    /// Bind navigation once per worker.
    pub(super) const fn new(instruments: I, elements: E, names: N) -> Self {
        Self {
            instruments,
            elements,
            names,
        }
    }
    /// Pushes every token under `at` onto the name being made.
    fn push_tokens(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        at: Position,
        gap: &mut Gap,
    ) {
        for each in self.elements.children(tree.elements, at) {
            if self.is_token(tree, each) == Leaf::Node {
                self.push_tokens(tree, symbols, each, gap);
            } else {
                self.push_token(tree, symbols, each, gap);
            }
        }
    }
}
impl<I: Instruments, E: RustColumnsServicePort, N: SpellingServicePort> NavigationServicePort
    for NavigationService<I, E, N>
{
    fn kind(&self, tree: &RustTree<'_>, at: Position) -> Kind {
        types::kind_of(self.elements.kind_at(tree.elements, at))
    }

    fn start(&self, tree: &RustTree<'_>, at: Position) -> Offset {
        self.elements.start_at(tree.elements, at)
    }

    fn end(&self, tree: &RustTree<'_>, at: Position) -> Offset {
        self.elements.end_at(tree.elements, at)
    }

    fn is_token(&self, tree: &RustTree<'_>, at: Position) -> Leaf {
        Leaf::from(self.elements.form(tree.elements, at))
    }

    fn parent(&self, tree: &RustTree<'_>, at: Position) -> Position {
        self.elements.parent_at(tree.elements, at)
    }

    fn last_descendant(&self, tree: &RustTree<'_>, at: Position) -> Position {
        Position::from(u32::from(Element::from((tree.elements, at)).subtree_end).saturating_sub(1))
    }

    fn is_root(&self, tree: &RustTree<'_>, at: Position) -> Rootness {
        if self.parent(tree, at) == at {
            Rootness::Root
        } else {
            Rootness::Inner
        }
    }

    fn child(&self, tree: &RustTree<'_>, of: Position, wanted: Kind) -> FoundPosition {
        FoundPosition::from(
            self.elements
                .children(tree.elements, of)
                .find(|each| self.kind(tree, *each) == wanted),
        )
    }

    fn first_node(&self, tree: &RustTree<'_>, of: Position) -> FoundPosition {
        FoundPosition::from(
            self.elements
                .children(tree.elements, of)
                .find(|each| self.is_token(tree, *each) == Leaf::Node),
        )
    }

    fn first_body(&self, tree: &RustTree<'_>, of: Position) -> FoundPosition {
        FoundPosition::from(self.elements.children(tree.elements, of).find(|each| {
            (self.is_token(tree, *each) == Leaf::Node)
                && self.kind(tree, *each) != Kind::Node(Node::Attr)
        }))
    }

    fn node_after(&self, tree: &RustTree<'_>, of: Position, marker: Kind) -> FoundPosition {
        let mut after = false;
        for each in self.elements.children(tree.elements, of) {
            if after && (self.is_token(tree, each) == Leaf::Node) {
                return FoundPosition::Found(each);
            }
            after |= (self.is_token(tree, each) == Leaf::Token) && self.kind(tree, each) == marker;
        }
        FoundPosition::Absent
    }

    fn name_text(&self, tree: &RustTree<'_>, of: Position) -> FoundSymbol {
        // A grammar name is a single terminal. Its span includes any raw identifier prefix.
        let name = Element::from((tree.elements, of));
        FoundSymbol::from(match name.children {
            [only] if self.is_token(tree, *only) == Leaf::Token => Some(RustSpelling::Source(
                Element::from((tree.elements, *only)).span,
            )),
            _ => None,
        })
    }

    fn ancestors<'a>(
        &'a self,
        tree: &'a RustTree<'a>,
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

    fn written(&self, from: Offset, to: Offset) -> RustSpelling {
        RustSpelling::Source(ByteSpan {
            start: from,
            end: to,
        })
    }

    fn push_token(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        at: Position,
        gap: &mut Gap,
    ) {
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
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        at: Position,
    ) -> RustNameStart {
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
    fn is_inside(&self, tree: &RustTree<'_>, at: Position, wanted: Kind) -> Containment {
        if self
            .ancestors(tree, at)
            .any(|each| self.kind(tree, each) == wanted)
        {
            Containment::Inside
        } else {
            Containment::Outside
        }
    }

    fn has_child(&self, tree: &RustTree<'_>, at: Position, wanted: Kind) -> Offspring {
        match self.child(tree, at, wanted) {
            FoundPosition::Found(_) => Offspring::Has,
            FoundPosition::Absent => Offspring::Lacks,
        }
    }

    fn derived(&self, symbols: &mut NameBuffer, text: NameText<'_>) -> RustSpelling {
        self.names.derived(symbols, text)
    }

    fn is_type(&self, tree: &RustTree<'_>, at: Position) -> Typeness {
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
