//! Contract for interpreting walked JSON syntax elements as relation column values.

use crate::domain::file_view::types::{JsonFile, JsonSyntax, ModelledFile};
use crate::domain::model::types::JsonModel;
use crate::domain::syntax::types::Keyness;
use ryo_language::{Dictionary, Flag, Integer, MappingKind, Position, Symbol, ValueKind};

/// Value, container, and ordinal queries over a walked JSON syntax tree.
pub(crate) trait WalkedValuesServicePort<I: ryo_language::Instruments>:
    Clone + Send + Sync + 'static
{
    /// Populates the container model lazily on first call and returns immutable views.
    fn modelled<'a>(&self, file: &'a mut JsonFile<'_, I>) -> ModelledFile<'a, I>;

    /// What a value is: nothing for an element that is no value.
    fn value_kind(&self, syntax: &JsonSyntax<'_, I>, at: Position) -> Option<ValueKind>;

    /// Whether the string `at` is the name of a member: the first string of the member it is in.
    fn keyness(&self, syntax: &JsonSyntax<'_, I>, at: Position) -> Keyness;

    /// The value of the member: the last of its children that is a value.
    fn value_of(&self, syntax: &JsonSyntax<'_, I>, member: Position) -> Option<Position>;

    /// The element that holds `container`: the file's value, the name of the member whose value it is, or itself.
    fn holder(&self, syntax: &JsonSyntax<'_, I>, container: Position) -> Position;

    /// The element a mapping is known by: the file when the object is the file's value, else the object.
    fn mapping_id(&self, syntax: &JsonSyntax<'_, I>, object: Position) -> Position;

    /// How the object is written (`Standard`, `SequenceMember`, or `Inline`).
    fn mapping_kind(&self, syntax: &JsonSyntax<'_, I>, object: Position) -> MappingKind;

    /// The text the element at `at` spans, interned as a symbol.
    fn spanned(
        &self,
        syntax: &JsonSyntax<'_, I>,
        words: &mut Dictionary<I>,
        at: Position,
    ) -> Symbol;

    /// What the library decoded of the string at `at`; falls back to written text when undecoded.
    fn decoded_name(
        &self,
        syntax: &JsonSyntax<'_, I>,
        words: &mut Dictionary<I>,
        at: Position,
    ) -> Symbol;

    /// What the string value at `at` says, as decoded; `NO_SYMBOL` for any other value.
    fn said(&self, syntax: &JsonSyntax<'_, I>, words: &mut Dictionary<I>, at: Position) -> Symbol;

    /// The value at `at` as a boolean flag: raised for `true`.
    fn boolean(&self, syntax: &JsonSyntax<'_, I>, at: Position) -> Flag;

    /// The value at `at` as a signed 64-bit integer when it is one; zero for every other.
    fn integer(&self, syntax: &JsonSyntax<'_, I>, at: Position) -> Integer;

    /// The value at `at` as a binary64 float string; `NO_SYMBOL` for every other.
    fn float(&self, syntax: &JsonSyntax<'_, I>, words: &mut Dictionary<I>, at: Position) -> Symbol;

    /// The numeric base of an integer (`10`); zero for every other.
    fn radix(&self, syntax: &JsonSyntax<'_, I>, at: Position) -> Integer;

    /// The text of the comment at `at` between its delimiters, interned as a symbol.
    fn comment_text(
        &self,
        syntax: &JsonSyntax<'_, I>,
        words: &mut Dictionary<I>,
        at: Position,
    ) -> Symbol;

    /// The place the member or value at `at` holds in its container.
    fn place(&self, model: &JsonModel, at: Position) -> Integer;

    /// The place an object holds among the mappings of an array, otherwise zero.
    fn mapping_ordinal(
        &self,
        syntax: &JsonSyntax<'_, I>,
        model: &JsonModel,
        object: Position,
    ) -> Integer;
}
