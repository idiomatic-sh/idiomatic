//! Contract for the `references` domain concept.

use super::types::{Called, Usage};
use crate::domain::file_view::types::FileParts;
use ryo_language::{CallArgumentRow, DecoratesRow, Dictionary, ReferenceRow, StaticCallRow, Tree};

/// Operations provided by the `references` domain concept.
pub(crate) trait ReferencesServicePort {
    /// Named path segments in source order, excluding generic arguments.
    fn segments(
        &self,
        tree: &Tree<'_>,
        path: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Symbol>;

    /// The name of the path at `path`, its segments joined with `::`; nothing for a path that writes none.
    fn name(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        path: ryo_language::Position,
    ) -> Option<ryo_language::Symbol>;

    /// Whether the path at `at` is a use of a name: `a::b::c` parses as nested qualifier paths, and only the outermost is a reference, and
    /// the paths of a `use` are imports.
    fn is_written_use(&self, tree: &Tree<'_>, at: ryo_language::Position) -> Usage;

    /// What the call at `at` calls: the path written out as its callee, or the name a method is called by.
    fn called(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> Option<Called>;

    /// The name an attribute is written with: the path it names, or `cfg` and `cfg_attr` for the two the parser reads apart.
    fn attribute_target(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        attribute: ryo_language::Position,
    ) -> Option<ryo_language::Symbol>;

    /// The arguments the attribute at `attribute` passes, as written: what its delimiters hold (`Clone, Debug` of `#[derive(Clone, Debug)]`,
    /// `test` of `#[cfg(test)]`), the value of `#[name = value]`, or nothing for an attribute that is only a path.
    fn attribute_arguments(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        attribute: ryo_language::Position,
    ) -> ryo_language::Symbol;

    /// The single name passed through parentheses or a borrow, if any.
    fn passed(&self, tree: &Tree<'_>, argument: ryo_language::Position) -> ryo_language::Symbol;

    /// Path references, including the expanded syntax of the file.
    fn reference_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ReferenceRow>;
    /// Written call targets in unexpanded syntax.
    fn static_call_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = StaticCallRow>;
    /// Arguments in parameter order, including each method receiver.
    fn call_argument_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = CallArgumentRow>;
    /// Attributes of named declarations in declaration order.
    fn decorates_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = DecoratesRow>;
}
