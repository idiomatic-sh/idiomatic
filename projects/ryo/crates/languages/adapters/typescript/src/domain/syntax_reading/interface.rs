//! Contract for reading a walked TypeScript file's syntax tree and interning row text cells.

use super::types::{NameMark, WordSink};
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::model::types::WordBuffer;
use crate::domain::syntax::types::{Kind, Leaf};
use ryo_language::{
    ByteSlice, Decoded, Dictionary, KindBits, NameText, Offset, ParameterKind, Position,
    PropertyId, Symbol,
};

/// Operations for reading a walked `TypeScriptFile`'s syntax tree and interning words into `WordSink`.
pub(crate) trait SyntaxReading {
    /// Numeric literals projected with the selected file and decoding operations.
    type Numbers<I: ryo_language::Instruments, V: FileView, D: Decoded>: WriteNumbers<Kit = I, Views = V, Decoder = D>;

    /// Builds a `WordSink` borrowing `words` and clearing `built` while retaining its capacity.
    fn word_sink<'w, K>(
        &self,
        words: &'w mut Dictionary<K>,
        built: &'w mut WordBuffer,
    ) -> WordSink<'w, K>
    where
        K: ryo_language::Instruments;

    /// The kind of the element at `at`, as the number the table holds.
    fn kind_bits(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> KindBits;

    /// The typed kind of the element at `at`.
    fn kind(&self, file: &TypeScriptFile<'_, impl ryo_language::Instruments>, at: Position)
    -> Kind;

    /// Whether the element at `at` is a token (leaf) or a node.
    fn is_token(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Leaf;

    /// The parent of the element at `at`; the root is its own.
    fn parent(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position;

    /// The children of the element at `at`, nodes and tokens in source order.
    fn children<'a>(
        &self,
        file: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;

    /// Where the element at `at` starts.
    fn start_of(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Offset;

    /// Where the element at `at` ends.
    fn end_of(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Offset;

    /// The text the library decoded for the token at `at`.
    fn decoded_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<NameText<'a>>;

    /// The scalar the parser gave the element at `at` under `property`.
    fn property_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
        property: PropertyId,
    ) -> Option<NameText<'a>>;

    /// The last element below the element at `at`, in pre-order; `at` itself when it has none.
    fn last(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position;

    /// Every element of the file.
    fn positions<'a>(
        &self,
        file: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = Position> + 'a;

    /// The bytes of the element at `at`, as the file spells them.
    fn written<'a>(
        &self,
        file: &TypeScriptFile<'a, impl ryo_language::Instruments>,
        at: Position,
    ) -> NameText<'a>;

    /// The cell of the text of the element at `at`, as it is written.
    fn spelling(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;

    /// The name of the kind of the element at `at`, as the `kind` column of the tree holds it.
    fn kind_symbol(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;

    /// How the parameter at `at` takes its argument.
    fn parameter_kind(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ParameterKind;

    /// The cell of a text derived from the file.
    fn derived(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol;

    /// The text of a cell `words` interned, when it has one.
    fn text_of<'a>(
        &self,
        words: &'a WordSink<'_, impl ryo_language::Instruments>,
        symbol: Symbol,
    ) -> Option<NameText<'a>>;

    /// Begins a name made of parts: where its parts start.
    fn begin_name(&self, words: &mut WordSink<'_, impl ryo_language::Instruments>) -> NameMark;

    /// Adds a text to the name being made.
    fn push_text(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        text: NameText<'_>,
    );

    /// Adds the bytes `start..end` of `source` to the name being made.
    fn push_span(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        source: ByteSlice<'_>,
        start: Offset,
        end: Offset,
    );

    /// Adds the text of a cell to the name being made.
    fn push_name(&self, words: &mut WordSink<'_, impl ryo_language::Instruments>, symbol: Symbol);

    /// The cell of the name made from the parts since `from`.
    fn end_name(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        from: NameMark,
    ) -> Symbol;
}

/// Whole-file numeric literal projection.
pub(crate) trait WriteNumbers {
    /// Worker recorder.
    type Kit: ryo_language::Instruments;
    /// Node identities and literal spellings.
    type Views: FileView;
    /// Numeric digit comparisons.
    type Decoder: Decoded;
    /// Bind the selected collaborators once for this worker.
    fn new(instruments: Self::Kit, views: Self::Views, decoded: Self::Decoder) -> Self;

    /// Whether the written digits survive the parser's numeric conversion.
    fn exactness_of(
        &self,
        kind: NameText<'_>,
        value: NameText<'_>,
        raw: NameText<'_>,
    ) -> ryo_language::Flag;

    /// Emit the file's numeric literal rows in their original order.
    fn numeric_literal_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::NumericLiteralRow>,
    );
}
