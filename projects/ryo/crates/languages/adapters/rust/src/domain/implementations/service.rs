//! Rust implementation headers and the shared index of unambiguous local type names.

use super::constants::{MANY, OMITTED};
use super::types::{Header, Opening};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{child, end, is_token, kind, name_text, push_token, start};
use crate::domain::syntax::types::{Gap, Kind, Leaf};
use crate::domain::tokens::types::Token;
use ryo_language::Tree;

/// Pushes the header of the `impl` under `at` onto the name being made, token by token: what is written after the `impl` keyword up to
/// its body, its attributes, generic parameter lists, generic argument lists and where clause left out, the white space and comments
/// between two tokens one space.
fn header(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    at: ryo_language::Position,
    opened: &mut Opening,
    gap: &mut Gap,
) {
    for each in
        ryo_language::ElementReads::children(&ryo_language::ElementReadsService, tree.elements, at)
    {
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
            header(tree, symbols, each, opened, gap);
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

/// The header of the `impl` at `at`: its name (`Display for Point` of `impl<T: X> Display for Point<T> where T: Y`),
/// from its `impl` keyword to its body.
fn implemented(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    at: ryo_language::Position,
) -> Option<Header> {
    let begun = ryo_language::Names::begin_name(&ryo_language::NamesService, symbols);
    let mut gap = Gap::Start;
    header(tree, symbols, at, &mut Opening::Before, &mut gap);
    let name =
        ryo_language::Names::end_name(&ryo_language::NamesService, symbols, tree.source, begun);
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

/// Stateless service implementing `Implementations`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ImplementationsService;

impl super::interface::Implementations for ImplementationsService {
    type Index<'i, I: ryo_language::Instruments + 'i> = super::types::ImplementationNames<'i, I>;
    fn index<'i, I>(&self, instruments: &'i I) -> Self::Index<'i, I>
    where
        I: ryo_language::Instruments,
    {
        super::types::ImplementationNames { instruments }
    }

    fn implemented(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> Option<Header> {
        implemented(tree, symbols, at)
    }
}

impl<I: ryo_language::Instruments> super::interface::Index
    for super::types::ImplementationNames<'_, I>
{
    /// What the file declares once by the name `name`, a `struct` or an `enum`: the first time it is asked, the file is read for them
    /// once and the count of each name is noted. A name declared twice is declared by neither.
    fn declared_once(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        name: ryo_language::Symbol,
    ) -> Option<ryo_language::Position> {
        if ryo_language::Notes::has_noted_words(&ryo_language::NotesService, symbols)
            == ryo_language::Noted::Nothing
        {
            let mark = self
                .instruments
                .enter(ryo_language::PointName::from(concat!(
                    module_path!(),
                    stringify!(::),
                    stringify!(ImplementationNames.index)
                )));
            ryo_language::Notes::note_word(
                &ryo_language::NotesService,
                symbols,
                ryo_language::CellWord::from(0),
            );
            for at in ryo_language::ElementReads::positions(
                &ryo_language::ElementReadsService,
                tree.elements,
            ) {
                if !matches!(kind(tree, at), Kind::Node(Node::Struct | Node::Enum)) {
                    continue;
                }
                let Some(declared) =
                    child(tree, at, Kind::Node(Node::Name)).and_then(|each| name_text(tree, each))
                else {
                    continue;
                };
                let before =
                    ryo_language::Notes::note_of(&ryo_language::NotesService, symbols, declared);
                ryo_language::Notes::set_note(
                    &ryo_language::NotesService,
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
        let recorded = ryo_language::Notes::note_of(&ryo_language::NotesService, symbols, name);
        if recorded == ryo_language::NameNote::from(0) || recorded == MANY {
            None
        } else {
            Some(ryo_language::Position::from(u32::from(recorded) - 1))
        }
    }
}
