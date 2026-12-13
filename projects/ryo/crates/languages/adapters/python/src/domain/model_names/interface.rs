//! The `model_names` concept's interface.

use super::types::{FactWords, FixedWords, NameCode, NameTable, NameWords};
use crate::domain::qualification::types::Version;

use ryo_language::{Dictionary, NameText, Symbol};

/// The `model_names` concept interface.
pub(crate) trait ModelNames: InternNames + FindName {
    /// Ordered word batches tied to the requesting worker.
    type Batch<I: ryo_language::Instruments>: BatchNames + Clone + Send + Sync;
    /// Bind the worker kit for all batches of fixed names.
    fn batch<I>(&self, instruments: I) -> Self::Batch<I>
    where
        I: ryo_language::Instruments;

    /// The text of the name `code`; none for the code of no name and for the unknown names of a wildcard import.
    #[must_use = "returns a value that should be used by the caller"]
    fn text_of<'a>(&self, table: &'a NameTable, code: NameCode) -> Option<NameText<'a>>;

    /// The language version whose builtins first have the name `code`, when they have it.
    #[must_use = "returns a value that should be used by the caller"]
    fn builtin_of(&self, table: &NameTable, code: NameCode) -> Option<Version>;

    /// The word of `text` among the file's words.
    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol;

    /// The word of the name `code`, interned the first time a filler writes it into `words` and written from `known` after that;
    /// the unknown word of a wildcard import for the names one binds. A kept word is written only while `words` still holds the
    /// name's text at it: the fillers of one file may each be handed words of their own, and a word of other words is interned
    /// again.
    fn name_word(
        &self,
        names: &NameTable,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut NameWords,
        code: NameCode,
    ) -> Symbol;

    /// The word of a fixed text of the vocabulary: the word of its handle, the same in every file of the run, when the run's fixed
    /// names hold the text; word 0 for the empty text, which is no fixed name; a word of the file for any other text. The handle is
    /// found by the text once for a worker and kept by where the text stands in the program, so a row costs one look there and
    /// never a hash of the text.
    fn fixed_word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FixedWords,
        text: NameText<'static>,
    ) -> Symbol;

    /// Forgets the words of the last file's names, keeping the buffers. The handles of the fixed texts hold for the run.
    fn clear_words(&self, known: &mut FactWords);
}

/// Resolve a complete vocabulary for a projection in declaration order.
pub(crate) trait BatchNames {
    /// Preserve dictionary insertion order, duplicates and the empty symbol.
    fn fixed_words<const N: usize>(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FixedWords,
        names: [NameText<'static>; N],
    ) -> [Symbol; N];
}

/// Intern the spellings observed during one pass over a file.
pub(crate) trait InternNames {
    /// The code of `text`, added to the table when the file has not named it yet.
    fn intern(&self, table: &mut NameTable, text: NameText<'_>) -> NameCode;
}

/// Find an existing spelling without growing the file’s name table.
pub(crate) trait FindName {
    /// The code `text` has in the table, when it is a name of the file.
    #[must_use = "returns a value that should be used by the caller"]
    fn find(&self, table: &NameTable, text: NameText<'_>) -> Option<NameCode>;
}
