//! Contract for reading a walked TypeScript file's syntax tree and interning row text cells.
use super::types::{ElementProperty, InternedText, TypeScriptDecodedText, WordSink};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::model::types::WordBuffer;
use crate::domain::syntax::types::{Kind, Leaf};
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::KindBits;
use ryo_language::NameText;
use ryo_language::NumericLiteralRow;
use ryo_language::Offset;
use ryo_language::ParameterKind;
use ryo_language::Position;
use ryo_language::PropertyId;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;

/// Operations for reading a walked `TypeScriptFile`'s syntax tree and interning words into `WordSink`.
pub(crate) trait SyntaxReadingServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Builds a `WordSink` borrowing `words` and clearing `built` while retaining its capacity.
    fn word_sink<'w>(&self, words: &'w mut Dictionary, built: &'w mut WordBuffer) -> WordSink<'w>;

    /// The kind of the element at `at`, as the number the table holds.
    fn kind_bits(&self, file: &TypeScriptFile<'_>, at: Position) -> KindBits;

    /// The typed kind of the element at `at`.
    fn kind(&self, file: &TypeScriptFile<'_>, at: Position) -> Kind;

    /// Whether the element at `at` is a token (leaf) or a node.
    fn is_token(&self, file: &TypeScriptFile<'_>, at: Position) -> Leaf;

    /// The parent of the element at `at`; the root is its own.
    fn parent(&self, file: &TypeScriptFile<'_>, at: Position) -> Position;

    /// The children of the element at `at`, nodes and tokens in source order.
    fn children<'a>(
        &'a self,
        file: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;

    /// Direct AST children without tokens or extra elements.
    fn nodes<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;

    /// Whether a string literal is the module specifier of an import, export or require call.
    fn specifier(&self, tree: &TypeScriptFile<'_>, at: Position) -> Flag;

    /// Where the element at `at` starts.
    fn start_of(&self, file: &TypeScriptFile<'_>, at: Position) -> Offset;

    /// Where the element at `at` ends.
    fn end_of(&self, file: &TypeScriptFile<'_>, at: Position) -> Offset;

    /// The text the library decoded for the token at `at`.
    fn decoded_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> TypeScriptDecodedText<'a>;

    /// The scalar the parser gave the element at `at` under `property`.
    fn property_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_>,
        at: Position,
        property: PropertyId,
    ) -> ElementProperty<'a>;

    /// The last node in preorder below `at`, or `at` itself when it has no child nodes.
    fn last(&self, file: &TypeScriptFile<'_>, at: Position) -> Position;

    /// Every element of the file.
    fn positions<'a>(&'a self, file: &'a TypeScriptFile<'_>)
    -> impl Iterator<Item = Position> + 'a;

    /// The bytes of the element at `at`, as the file spells them.
    fn written<'a>(&self, file: &TypeScriptFile<'a>, at: Position) -> NameText<'a>;

    /// The cell of the text of the element at `at`, as it is written.
    fn spelling(&self, file: &TypeScriptFile<'_>, words: &mut WordSink<'_>, at: Position)
    -> Symbol;

    /// The name of the kind of the element at `at`, as the `kind` column of the tree holds it.
    fn kind_symbol(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol;

    /// How the parameter at `at` takes its argument.
    fn parameter_kind(&self, file: &TypeScriptFile<'_>, at: Position) -> ParameterKind;

    /// The cell of a text derived from the file.
    fn derived(&self, words: &mut WordSink<'_>, text: NameText<'_>) -> Symbol;

    /// The text of a cell `words` interned, when it has one.
    fn text_of<'a>(&self, words: &'a WordSink<'_>, symbol: Symbol) -> InternedText<'a>;

    /// Emit the file's numeric literal rows in their original order.
    type NumericLiteralRows<'a, Out:RowsServicePort<NumericLiteralRow>+'a>:From<(&'a Self,&'a mut Out)>+NumericLiteralRowsServicePort where Self:'a;
}

/// Borrow the destination for the current file.
pub(crate) trait NumericLiteralRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn numeric_literal_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}
