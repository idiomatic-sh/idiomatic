//! Contract for converting walked TOML keys and scalar values into typed row cells.

use crate::domain::file_view::types::{ModelledFile, TomlSyntax};
use crate::domain::model::types::Stringness;
use ryo_language::{Dictionary, Flag, Integer, Position, Symbol, ValueKind};

/// Operations converting walked TOML syntax elements into row cells.
pub(crate) trait WalkedValues {
    /// Stream the entry rows of a requested file.
    fn entry_rows(
        &self,
        document: ModelledFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::EntryRow>,
    );
    /// Stream the sequence element rows of a requested file.
    fn sequence_element_rows(
        &self,
        document: ModelledFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::SequenceElementRow>,
    );
    /// Stream the string literal rows of a requested file.
    fn string_literal_rows(
        &self,
        syntax: TomlSyntax<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::StringLiteralRow>,
    );
    /// The key the part at `at` says, as a name: a bare key is itself, a quoted one is what the library decoded.
    fn key_name(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;

    /// The text the element at `at` spans, as a name.
    fn spanned(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;

    /// What the token at `at` says as the library decoded it, as a name; nothing for a token it did not decode, or refused.
    fn decoded_name(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol>;

    /// What the string value at `at` says, as the library decoded it; no name for a value that is no string, or one it refused.
    fn said(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        at: Option<Position>,
    ) -> Symbol;

    /// The value at `at` as a yes or no when it is a boolean the library decoded: raised for `true`; lowered for every other.
    fn boolean(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        at: Option<Position>,
    ) -> Flag;

    /// The value at `at` as a whole number when it is an integer the library decoded; zero for every other kind and for no value.
    fn integer(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        at: Option<Position>,
    ) -> Integer;

    /// The value at `at` as the library decoded it when it is of `wanted` kind, a float or a date-time, as text.
    fn decoded_as(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        at: Option<Position>,
        wanted: ValueKind,
    ) -> Symbol;

    /// The base the integer at `at` is written in, by its prefix as the TOML grammar writes it; zero for every other kind and for no value.
    fn radix(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        at: Option<Position>,
    ) -> Integer;

    /// Whether the string at `at` is a value or a part of a key.
    fn stringness(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Stringness;
}
