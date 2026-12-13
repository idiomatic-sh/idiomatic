//! Rust implementation headers and the shared index of unambiguous local type names.

use super::constants::{MANY, OMITTED};
use super::types::{Header, Opening};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{child, end, is_token, kind, name_text, push_token, start};
use crate::domain::syntax::types::{Gap, Kind, Leaf};
use crate::domain::tokens::types::Token;
use ryo_language::Tree;

/// Read implementations with the selected syntax services.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ImplementationsService<E, N> {
    /// Element traversal.
    elements: E,
    /// Composite name builder.
    names: N,
}
impl<E: ryo_language::ElementReads, N: ryo_language::Names> ImplementationsService<E, N> {
    /// Bind the readers selected for this worker.
    #[must_use = "keep the selected worker"]
    pub(crate) const fn new(elements: E, names: N) -> Self {
        Self { elements, names }
    }
    /// Pushes the header of the `impl` under `at` onto the name being made, token by token: what is written after the `impl` keyword up to
    /// its body, its attributes, generic parameter lists, generic argument lists and where clause left out, the white space and comments
    /// between two tokens one space.
    fn header(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
        opened: &mut Opening,
        gap: &mut Gap,
    ) {
        for each in self.elements.children(tree.elements, at) {
            let element = kind(tree, each);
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
            if is_token(tree, each) == Leaf::Node {
                self.header(tree, symbols, each, opened, gap);
                continue;
            }
            if *opened == Opening::Before {
                if element == Kind::Token(Token::ImplKw) {
                    *opened = Opening::Header;
                }
                continue;
            }
            push_token(tree, symbols, each, gap);
        }
    }
}
impl<E: ryo_language::ElementReads, N: ryo_language::Names> super::interface::Implementations
    for ImplementationsService<E, N>
{
    fn implemented(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> Option<Header> {
        let begun = self.names.begin_name(symbols);
        let mut gap = Gap::Start;
        self.header(tree, symbols, at, &mut Opening::Before, &mut gap);
        let name = self.names.end_name(symbols, tree.source, begun);
        if gap == Gap::Start {
            return None;
        }
        let keyword = child(tree, at, Kind::Token(Token::ImplKw))?;
        Some(Header {
            name,
            from: start(tree, keyword),
            to: child(tree, at, Kind::Node(Node::AssocItemList))
                .map_or_else(|| end(tree, at), |body| start(tree, body)),
        })
    }
}

/// File-local index of unambiguous implementation targets.
pub(crate) struct ImplementationNames<E, N, I> {
    /// Element traversal.
    elements: E,
    /// Per-file declaration counts.
    notes: N,
    /// Worker measuring kit.
    instruments: I,
}
impl<E: ryo_language::ElementReads, N: ryo_language::Notes, I: ryo_language::Instruments>
    ImplementationNames<E, N, I>
{
    /// Bind the readers selected for this worker.
    #[must_use = "keep the selected worker"]
    pub(crate) const fn new(elements: E, notes: N, instruments: I) -> Self {
        Self {
            elements,
            notes,
            instruments,
        }
    }
}
impl<E: ryo_language::ElementReads, N: ryo_language::Notes, I: ryo_language::Instruments>
    super::interface::Index for ImplementationNames<E, N, I>
{
    /// What the file declares once by the name `name`, a `struct` or an `enum`: the first time it is asked, the file is read for them
    /// once and the count of each name is noted. A name declared twice is declared by neither.
    fn declared_once(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        name: ryo_language::Symbol,
    ) -> Option<ryo_language::Position> {
        if self.notes.has_noted_words(symbols) == ryo_language::Noted::Nothing {
            let mark = self
                .instruments
                .enter(ryo_language::PointName::from(concat!(
                    module_path!(),
                    stringify!(::),
                    stringify!(ImplementationNames.index)
                )));
            self.notes
                .note_word(symbols, ryo_language::CellWord::from(0));
            for at in self.elements.positions(tree.elements) {
                if !matches!(kind(tree, at), Kind::Node(Node::Struct | Node::Enum)) {
                    continue;
                }
                let Some(declared) =
                    child(tree, at, Kind::Node(Node::Name)).and_then(|each| name_text(tree, each))
                else {
                    continue;
                };
                let before = self.notes.note_of(symbols, declared);
                self.notes.set_note(
                    symbols,
                    declared,
                    if before == ryo_language::NameNote::from(0) {
                        ryo_language::NameNote::from(u32::from(at) + 1)
                    } else {
                        MANY
                    },
                );
            }
            self.instruments.leave(mark, &[]);
        }
        let recorded = self.notes.note_of(symbols, name);
        if recorded == ryo_language::NameNote::from(0) || recorded == MANY {
            None
        } else {
            Some(ryo_language::Position::from(u32::from(recorded) - 1))
        }
    }
}
