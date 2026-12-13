//! Rust implementation headers and the shared index of unambiguous local type names.

use super::constants::{MANY, OMITTED};
use super::types::{Header, Opening};
use crate::domain::nodes::types::Node;
use crate::domain::rust_syntax::interface::RustSyntax as _;

use crate::domain::syntax::types::{Gap, Kind, Leaf};
use crate::domain::tokens::types::Token;
use ryo_language::Tree;

/// Read implementations with the worker selected at the provider root.
#[derive(Clone, Debug)]
pub(crate) struct ImplementationsService<V, E, N, A, I> {
    /// Rust syntax reader.
    reader: V,
    /// Element traversal.
    elements: E,
    /// Composite name builder.
    names: N,
    /// File-local name counts.
    notes: A,
    /// Worker measuring kit.
    instruments: I,
}
impl<
    V: crate::domain::file_view::interface::ReadFile,
    E: ryo_language::ElementReads,
    N: ryo_language::Names,
    A: ryo_language::Notes,
    I: ryo_language::Instruments,
> ImplementationsService<V, E, N, A, I>
{
    /// Bind grammar and instrumentation once for this worker.
    #[must_use = "retain the selected reader"]
    pub(crate) const fn new(reader: V, elements: E, names: N, notes: A, instruments: I) -> Self {
        Self {
            reader,
            elements,
            names,
            notes,
            instruments,
        }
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
        let syntax = self.reader.syntax();
        for each in self.elements.children(tree.elements, at) {
            let element = syntax.kind(tree, each);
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
            if syntax.is_token(tree, each) == Leaf::Node {
                self.header(tree, symbols, each, opened, gap);
                continue;
            }
            if *opened == Opening::Before {
                if element == Kind::Token(Token::ImplKw) {
                    *opened = Opening::Header;
                }
                continue;
            }
            syntax.push_token(tree, symbols, each, gap);
        }
    }
}
impl<
    V: crate::domain::file_view::interface::ReadFile,
    E: ryo_language::ElementReads,
    N: ryo_language::Names,
    A: ryo_language::Notes,
    I: ryo_language::Instruments,
> super::interface::Implementations for ImplementationsService<V, E, N, A, I>
{
    fn implemented(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> Option<Header> {
        let syntax = self.reader.syntax();
        let begun = self.names.begin_name(symbols);
        let mut gap = Gap::Start;
        self.header(tree, symbols, at, &mut Opening::Before, &mut gap);
        let name = self.names.end_name(symbols, tree.source, begun);
        if gap == Gap::Start {
            return None;
        }
        let keyword = syntax.child(tree, at, Kind::Token(Token::ImplKw))?;
        Some(Header {
            name,
            from: syntax.start(tree, keyword),
            to: syntax
                .child(tree, at, Kind::Node(Node::AssocItemList))
                .map_or_else(|| syntax.end(tree, at), |body| syntax.start(tree, body)),
        })
    }
}
impl<
    V: crate::domain::file_view::interface::ReadFile,
    E: ryo_language::ElementReads,
    N: ryo_language::Names,
    A: ryo_language::Notes,
    I: ryo_language::Instruments,
> super::interface::Index for ImplementationsService<V, E, N, A, I>
{
    /// What the file declares once by the name `name`, a `struct` or an `enum`: the first time it is asked, the file is read for them
    /// once and the count of each name is noted. A name declared twice is declared by neither.
    fn declared_once(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        name: ryo_language::Symbol,
    ) -> Option<ryo_language::Position> {
        let syntax = self.reader.syntax();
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
                if !matches!(syntax.kind(tree, at), Kind::Node(Node::Struct | Node::Enum)) {
                    continue;
                }
                let Some(declared) = syntax
                    .child(tree, at, Kind::Node(Node::Name))
                    .and_then(|each| syntax.name_text(tree, each))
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
