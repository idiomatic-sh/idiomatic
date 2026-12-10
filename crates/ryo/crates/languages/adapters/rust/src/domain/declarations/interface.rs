//! Contract for the `declarations` domain concept.

use super::types::{Declaration, Implementation, Supertrait};
use crate::domain::refinements::types::Declared;
use crate::domain::syntax::types::Kind;
use ryo_language::Tree;

/// Operations provided by the `declarations` domain concept.
pub(crate) trait Declarations {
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

    /// The traits the trait at `at` requires, one for each bound that writes a path.
    fn supertraits<'a>(
        &self,
        tree: &'a Tree<'a>,
        symbols: &'a mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> impl Iterator<Item = Supertrait> + 'a;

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
