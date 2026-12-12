//! Contract for the `declarations` domain concept.

use super::types::{Declaration, Implementation, Supertrait};
use crate::domain::file_view::types::FileParts;
use crate::domain::refinements::types::Declared;
use crate::domain::syntax::types::Kind;
use ryo_language::{DefinesRow, Dictionary, InheritsRow, Rows, Tree};

/// Operations provided by the `declarations` domain concept.
pub(crate) trait Declarations {
    /// File writer sharing these syntax readers.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteDeclarations;

    /// Borrow the enclosing worker's kit for one requested batch.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// What a declaration is under the shared closed set of kinds every language answers in.
    fn declaration_kind(&self, declared: Declared) -> ryo_language::DeclarationKind;

    /// What a node that declares its own `NAME` declares.
    fn named_kind(&self, node: Kind) -> Option<Declared>;

    /// The name a leaf of a `use` tree binds, and what it declares: its `as` name, else its last
    /// segment, else, for `self`, the module the enclosing tree names. A glob binds no name of its
    /// own, a group is no leaf, and `as _` binds none.
    fn imported(&self, tree: &Tree<'_>, node: ryo_language::Position) -> Option<Declaration>;

    /// What the node at `at` declares, when it declares a name.
    fn declaration(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> Option<Declaration>;

    /// The element a declaration is known by: a binding by where its name is, any other declaration by where it starts.
    fn identity(
        &self,
        declaration: &Declaration,
        at: ryo_language::Position,
    ) -> ryo_language::Position;

    /// The name of what a declaration is, in Rust's own words: its refinement.
    fn refined(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        declaration: &Declaration,
    ) -> ryo_language::Symbol;

    /// Where a declaration's name is written.
    fn declaration_span(&self, declaration: &Declaration) -> ryo_language::ByteSpan;

    /// The bound positions of the trait at `at` that may name a supertrait.
    fn supertrait_bounds<'a>(
        &self,
        tree: &'a Tree<'a>,
        at: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a;

    /// The supertrait named by `bound`, when it writes a path.
    fn supertrait(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        bound: ryo_language::Position,
    ) -> Option<Supertrait>;

    /// The trait the `impl` at `at` implements, written before its `for`: what inherits it is the declaration of the type it is
    /// implemented for when that is a plain name the file declares once, otherwise (a type of another file or crate, a generic parameter, a
    /// reference, a slice) the `impl` itself.
    fn implementation(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> Option<Implementation>;
}

/// Stream declarations in source order, one relation per request.
pub(crate) trait WriteDeclarations {
    /// Declared names with refinements and lexical owners.
    fn defines_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<DefinesRow>,
    );
    /// Supertrait and implementation targets in syntax order.
    fn inherits_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<InheritsRow>,
    );
}
