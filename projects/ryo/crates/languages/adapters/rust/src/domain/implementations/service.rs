//! Rust implementation headers and the shared index of unambiguous local type names.
use super::constants::{MANY, OMITTED};
use super::interface::{Implementations, Index};
use super::types::{Header, ImplementationNames, Opening};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service as syntax;
use crate::domain::syntax::types::{Gap, Kind, Leaf};
use crate::domain::tokens::types::Token;
use ryo_language::author::concepts::notes::service::NoteAssignmentService;
use ryo_language::{
    CellWord, ElementReads, ElementReadsService, Instruments, NameNote, Names, NamesService, Noted,
    Notes, PointName, Position, Symbol, Symbols, Tree,
};

/// Pushes the header of the `impl` under `at` onto the name being made, token by token: what is written after the `impl` keyword up to
/// its body, its attributes, generic parameter lists, generic argument lists and where clause left out, the white space and comments
/// between two tokens one space.
fn header(
    tree: &Tree<'_>,
    symbols: &mut Symbols,
    at: Position,
    opened: &mut Opening,
    gap: &mut Gap,
) {
    for each in ElementReads::children(&ElementReadsService, tree.elements, at) {
        let element = syntax::kind(tree, each);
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
        if syntax::is_token(tree, each) == Leaf::Node {
            header(tree, symbols, each, opened, gap);
            continue;
        }
        if *opened == Opening::Before {
            if element == Kind::Token(Token::ImplKw) {
                *opened = Opening::Header;
            }
            continue;
        }
        syntax::push_token(tree, symbols, each, gap);
    }
}

/// The header of the `impl` at `at`: its name (`Display for Point` of `impl<T: X> Display for Point<T> where T: Y`),
/// from its `impl` keyword to its body.
fn implemented(tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> Option<Header> {
    let begun = Names::begin_name(&NamesService, symbols);
    let mut gap = Gap::Start;
    header(tree, symbols, at, &mut Opening::Before, &mut gap);
    let name = Names::end_name(&NamesService, symbols, tree.source, begun);
    if gap == Gap::Start {
        return None;
    }
    let keyword = syntax::child(tree, at, Kind::Token(Token::ImplKw))?;
    Some(Header {
        name,
        from: syntax::start(tree, keyword),
        to: syntax::child(tree, at, Kind::Node(Node::AssocItemList))
            .map_or_else(|| syntax::end(tree, at), |body| syntax::start(tree, body)),
    })
}

/// Stateless service implementing `Implementations`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ImplementationsService;

impl Implementations for ImplementationsService {
    type Index<'i, I: Instruments + 'i> = ImplementationNames<'i, I>;
    fn index<'i, I>(&self, instruments: &'i I) -> Self::Index<'i, I>
    where
        I: Instruments,
    {
        ImplementationNames { instruments }
    }

    fn implemented(&self, tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> Option<Header> {
        implemented(tree, symbols, at)
    }
}

impl<I: Instruments> Index for ImplementationNames<'_, I> {
    /// What the file declares once by the name `name`, a `struct` or an `enum`: the first time it is asked, the file is read for them
    /// once and the count of each name is noted. A name declared twice is declared by neither.
    fn declared_once(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        name: Symbol,
    ) -> Option<Position> {
        let notes = NoteAssignmentService::new(self.instruments);
        if Notes::has_noted_words(&notes, symbols) == Noted::Nothing {
            let mark = self.instruments.enter(PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ImplementationNames.index)
            )));
            Notes::note_word(&notes, symbols, CellWord::from(0));
            for at in ElementReads::positions(&ElementReadsService, tree.elements) {
                if !matches!(
                    syntax::kind(tree, at),
                    Kind::Node(Node::Struct | Node::Enum)
                ) {
                    continue;
                }
                let Some(declared) = syntax::child(tree, at, Kind::Node(Node::Name))
                    .and_then(|each| syntax::name_text(tree, each))
                else {
                    continue;
                };
                let before = Notes::note_of(&notes, symbols, declared);
                Notes::set_note(
                    &notes,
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
        let recorded = Notes::note_of(&notes, symbols, name);
        if recorded == NameNote::from(0) || recorded == MANY {
            None
        } else {
            Some(Position::from(u32::from(recorded) - 1))
        }
    }
}
