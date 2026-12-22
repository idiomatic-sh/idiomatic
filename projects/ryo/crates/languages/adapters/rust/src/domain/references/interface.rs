//! Contract for the `references` domain concept.
use super::types::AttributeTarget;
use super::types::CallTarget;
use super::types::PathName;
use super::types::Usage;
use crate::domain::file_view::types::FileParts;
use crate::domain::file_view::types::RustTree;
use crate::domain::spelling::types::Names as NameBuffer;
use crate::domain::spelling::types::RustSpelling;
use ryo_language::CallArgumentRow;
use ryo_language::DecoratesRow;
use ryo_language::Dictionary;
use ryo_language::Position;
use ryo_language::ReferenceRow;
use ryo_language::StaticCallRow;

/// Operations provided by the `references` domain concept.
pub(crate) trait ReferencesServicePort {
    /// Named path segments in source order, excluding generic arguments.
    fn segments(&self, tree: &RustTree<'_>, path: Position) -> impl Iterator<Item = RustSpelling>;

    /// The name of the path at `path`, its segments joined with `::`; nothing for a path that writes none.
    fn name(&self, tree: &RustTree<'_>, symbols: &mut NameBuffer, path: Position) -> PathName;

    /// Whether the path at `at` is a use of a name: `a::b::c` parses as nested qualifier paths, and only the outermost is a reference, and
    /// the paths of a `use` are imports.
    fn is_written_use(&self, tree: &RustTree<'_>, at: Position) -> Usage;

    /// What the call at `at` calls: the path written out as its callee, or the name a method is called by.
    fn called(&self, tree: &RustTree<'_>, symbols: &mut NameBuffer, at: Position) -> CallTarget;

    /// The name an attribute is written with: the path it names, or `cfg` and `cfg_attr` for the two the parser reads apart.
    fn attribute_target(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        attribute: Position,
    ) -> AttributeTarget;

    /// The arguments the attribute at `attribute` passes, as written: what its delimiters hold (`Clone, Debug` of `#[derive(Clone, Debug)]`,
    /// `test` of `#[cfg(test)]`), the value of `#[name = value]`, or nothing for an attribute that is only a path.
    fn attribute_arguments(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        attribute: Position,
    ) -> RustSpelling;

    /// The single name passed through parentheses or a borrow, if any.
    fn passed(&self, tree: &RustTree<'_>, argument: Position) -> RustSpelling;

    /// Path references, including the expanded syntax of the file.
    fn reference_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = ReferenceRow>;
    /// Written call targets in unexpanded syntax.
    fn static_call_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = StaticCallRow>;
    /// Arguments in parameter order, including each method receiver.
    fn call_argument_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = CallArgumentRow>;
    /// Attributes of named declarations in declaration order.
    fn decorates_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = DecoratesRow>;
}
