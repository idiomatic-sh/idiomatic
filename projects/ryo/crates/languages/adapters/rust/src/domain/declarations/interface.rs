//! Contract for the `declarations` domain concept.
use super::types::Declaration;
use super::types::FoundDeclaration;
use super::types::ImplementationMatch;
use super::types::IncompleteDeclaration;
use super::types::NamedKind;
use crate::domain::file_view::types::FileParts;
use crate::domain::refinements::types::Declared;
use crate::domain::syntax::types::Kind;
use ryo_language::ByteSpan;
use ryo_language::DeclarationKind;
use ryo_language::DefinesRow;
use ryo_language::Dictionary;
use ryo_language::InheritsRow;

use ryo_language::Position;

use crate::domain::file_view::types::RustTree;
use crate::domain::spelling::types::Names as NameBuffer;

/// Operations provided by the `declarations` domain concept.
pub(crate) trait DeclarationsServicePort {
    /// What a declaration is under the shared closed set of kinds every language answers in.
    fn declaration_kind(&self, declared: Declared) -> DeclarationKind;

    /// What a node that declares its own `NAME` declares.
    fn named_kind(&self, node: Kind) -> NamedKind;

    /// The name a leaf of a `use` tree binds, and what it declares: its `as` name, else its last
    /// segment, else, for `self`, the module the enclosing tree names. A glob binds no name of its
    /// own, a group is no leaf, and `as _` binds none.
    fn imported(&self, tree: &RustTree<'_>, node: Position) -> FoundDeclaration;

    /// What the node at `at` declares, when it declares a name.
    fn declaration(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        at: Position,
    ) -> FoundDeclaration;

    /// The element a declaration is known by: a binding by where its name is, any other declaration by where it starts.
    fn identity(&self, declaration: &Declaration, at: Position) -> Position;

    /// Where a declaration's name is written.
    fn declaration_span(&self, declaration: &Declaration) -> ByteSpan;

    /// The bound positions of the trait at `at` that may name a supertrait.
    fn supertrait_bounds<'a>(
        &'a self,
        tree: &'a RustTree<'a>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// The trait the `impl` at `at` implements, written before its `for`: what inherits it is the declaration of the type it is
    /// implemented for when that is a plain name the file declares once, otherwise (a type of another file or crate, a generic parameter, a
    /// reference, a slice) the `impl` itself.
    fn implementation(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        at: Position,
    ) -> ImplementationMatch;
    /// Declared names with refinements and lexical owners.
    fn defines_rows(
        &self,
        file: &mut FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = Result<DefinesRow, IncompleteDeclaration>>;
    /// Supertrait and implementation targets in syntax order.
    fn inherits_rows<'a>(
        &'a self,
        file: &'a mut FileParts<'_>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = InheritsRow> + 'a;
}
