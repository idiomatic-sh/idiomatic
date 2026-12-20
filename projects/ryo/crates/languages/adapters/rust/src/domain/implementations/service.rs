//! Rust implementation headers and the shared index of unambiguous local type names.
use super::constants::MANY;
use super::constants::OMITTED;
use super::interface::ImplementationsServicePort;
use super::types::Header;
use super::types::ImplHeader;
use super::types::Opening;
use super::types::UniqueDeclaration;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::navigation::types::FoundPosition;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Gap;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Leaf;
use crate::domain::tokens::types::Token;
use ryo_language::CellWord;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::names::interface::NamesServicePort as Names;
use ryo_language::author::concepts::notes::interface::NotesServicePort as Notes;
use ryo_language::author::concepts::notes::types::Noted;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::NameNote;
/// Rust implementations and their worker-bound policies.
#[derive(Clone)]
pub(super) struct ImplementationsService<I, E, A, N, O> {
    /// Worker recorder.
    instruments: I,
    /// Typed syntax element reader.
    elements: E,
    /// Syntax navigation selected by the worker.
    navigation: A,
    /// Derived name policy.
    names: N,
    /// Name multiplicity index.
    notes: O,
}
impl<I: Instruments, E: ElementReads, A: NavigationServicePort, N: Names, O: Notes>
    ImplementationsService<I, E, A, N, O>
{
    /// Bind the worker's reader dependencies once.
    pub(super) const fn new(
        instruments: I,
        elements: E,
        navigation: A,
        names: N,
        notes: O,
    ) -> Self {
        Self {
            instruments,
            elements,
            navigation,
            names,
            notes,
        }
    }
    /// Read both sides of a trait implementation header.
    fn header(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        at: Position,
        opened: &mut Opening,
        gap: &mut Gap,
    ) {
        for each in ElementReads::children(&self.elements, tree.elements, at) {
            let element = self.navigation.kind(tree, each);
            if element == Kind::Node(Node::AssocItemList) {
                *opened = Opening::Body;
                return;
            }
            if *opened == Opening::Body {
                return;
            }
            if OMITTED.contains(&element) {
                continue;
            }
            if self.navigation.is_token(tree, each) == Leaf::Node {
                self.header(tree, symbols, each, opened, gap);
                continue;
            }
            if *opened == Opening::Before {
                if element == Kind::Token(Token::ImplKw) {
                    *opened = Opening::Header;
                }
                continue;
            }
            self.navigation.push_token(tree, symbols, each, gap);
        }
    }
}
impl<I: Instruments, E: ElementReads, A: NavigationServicePort, N: Names, O: Notes>
    ImplementationsServicePort for ImplementationsService<I, E, A, N, O>
{
    fn implemented(&self, tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> ImplHeader {
        let begun = Names::begin_name(&self.names, symbols);
        let mut gap = Gap::Start;
        self.header(tree, symbols, at, &mut Opening::Before, &mut gap);
        let name = Names::end_name(&self.names, symbols, tree.source, begun);
        if gap == Gap::Start {
            return ImplHeader::Absent;
        }
        let FoundPosition::Found(keyword) =
            self.navigation.child(tree, at, Kind::Token(Token::ImplKw))
        else {
            return ImplHeader::Absent;
        };
        let to = match self
            .navigation
            .child(tree, at, Kind::Node(Node::AssocItemList))
        {
            FoundPosition::Found(body) => self.navigation.start(tree, body),
            FoundPosition::Absent => self.navigation.end(tree, at),
        };
        ImplHeader::Found(Header {
            name,
            from: self.navigation.start(tree, keyword),
            to,
        })
    }
    fn declared_once(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        name: Symbol,
    ) -> UniqueDeclaration {
        if Notes::has_noted_words(&self.notes, symbols) == Noted::Nothing {
            let mark = self.instruments.enter(PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ImplementationNames.index)
            )));
            Notes::note_word(&self.notes, symbols, CellWord::from(0));
            for at in ElementReads::positions(&self.elements, tree.elements) {
                if !matches!(
                    self.navigation.kind(tree, at),
                    Kind::Node(Node::Struct | Node::Enum)
                ) {
                    continue;
                }
                let Some(declared) =
                    Option::from(self.navigation.child(tree, at, Kind::Node(Node::Name)))
                        .and_then(|each| Option::from(self.navigation.name_text(tree, each)))
                else {
                    continue;
                };
                let before = Notes::note_of(&self.notes, symbols, declared);
                Notes::set_note(
                    &self.notes,
                    symbols,
                    declared,
                    if before == NameNote::from(0) {
                        NameNote::from(u32::from(at) + 1)
                    } else {
                        MANY
                    },
                );
            }
            self.instruments.leave(mark, &[]);
        }
        let recorded = Notes::note_of(&self.notes, symbols, name);
        if recorded == NameNote::from(0) || recorded == MANY {
            UniqueDeclaration::Absent
        } else {
            UniqueDeclaration::Unique(Position::from(u32::from(recorded) - 1))
        }
    }
}
