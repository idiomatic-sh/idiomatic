//! Contract for the `references` domain concept.

use super::types::{Called, Singleness, Usage};
use crate::domain::file_view::types::FileParts;
use ryo_language::{
    CallArgumentRow, DecoratesRow, Dictionary, ReferenceRow, Rows, StaticCallRow, Tree,
};

/// Operations provided by the `references` domain concept.
pub(crate) trait References {
    /// File writer for the same reference semantics.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteReferences;

    /// Bind a batch writer to the worker that requested these rows.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// Gives `each` the text of every segment of the path at `path`, in source order: the qualifier's
    /// first. A segment that is no name (`<T as Trait>`) has none.
    fn segments(
        &self,
        tree: &Tree<'_>,
        path: ryo_language::Position,
        each: &mut impl FnMut(ryo_language::Symbol),
    );

    /// Whether the path at `path` writes exactly one name.
    fn is_single(&self, tree: &Tree<'_>, path: ryo_language::Position) -> Singleness;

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

    /// The place of the attribute at `attribute` among the attributes of `declaration`.
    fn attribute_ordinal(
        &self,
        tree: &Tree<'_>,
        declaration: ryo_language::Position,
        attribute: ryo_language::Position,
    ) -> ryo_language::ChildOrdinal;

    /// The arguments the call at `call` hands its callee, in the order of the callee's parameters: the receiver of a method call, which
    /// its `self` parameter takes, then the arguments in the parentheses.
    fn arguments_of<'a>(
        &self,
        tree: &'a Tree<'a>,
        call: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a;

    /// The name the argument at `argument` hands on: the one name it writes, behind a reference, a dereference or parentheses; the
    /// unknown value when it is anything else (a call, a field, a literal, a path of several names).
    fn passed(&self, tree: &Tree<'_>, argument: ryo_language::Position) -> ryo_language::Symbol;
}

/// Write each relation in syntax order without collecting an intermediate result.
pub(crate) trait WriteReferences {
    /// Path references, including the expanded syntax of the file.
    fn reference_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ReferenceRow>,
    );
    /// Written call targets in unexpanded syntax.
    fn static_call_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<StaticCallRow>,
    );
    /// Arguments in parameter order, including each method receiver.
    fn call_argument_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<CallArgumentRow>,
    );
    /// Attributes of named declarations in declaration order.
    fn decorates_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<DecoratesRow>,
    );
}
