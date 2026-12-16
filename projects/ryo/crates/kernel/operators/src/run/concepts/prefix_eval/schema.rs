//! Resolve the compressed dispatch index for the active syntax vocabulary.
use crate::compare::types::LiteralWord;
use crate::prefix::types::PrefixKindDispatch;
use crate::prepare::concepts::prefix::types::{
    PrefixDispatchOffset, PrefixMatcherId, SyntaxPrefixProgram,
};
use crate::prepare::schema::KindDispatch;
use ryo_table::table::types::CellWord;

/// Borrowed view over a resolved kind-dispatch CSR table.
pub(super) struct KindDispatchView<'a> {
    /// CSR offsets indexed by `u16 KindBits`.
    pub(super) offsets: &'a [PrefixDispatchOffset],
    /// Flat CSR matcher entries.
    pub(super) entries: &'a [PrefixMatcherId],
}

impl<'a>
    From<(
        &'a SyntaxPrefixProgram,
        &[CellWord],
        &'a mut PrefixKindDispatch,
    )> for KindDispatchView<'a>
{
    /// Use the prepared index when possible. Otherwise reuse the worker's storage
    /// and invalidate it on either program or vocabulary changes.
    fn from(
        (program, kind_words, cache): (
            &'a SyntaxPrefixProgram,
            &[CellWord],
            &'a mut PrefixKindDispatch,
        ),
    ) -> Self {
        let matches_vocabulary = |stored: &[LiteralWord]| {
            stored
                .iter()
                .map(|word| word.0)
                .eq(kind_words.iter().copied().map(u64::from))
        };
        if !program.kind_offsets.is_empty() && matches_vocabulary(&program.kind_words_snapshot) {
            return Self {
                offsets: &program.kind_offsets,
                entries: &program.kind_entries,
            };
        }
        if cache.fingerprint != program.fingerprint || !matches_vocabulary(&cache.kind_words) {
            cache.fingerprint = program.fingerprint;
            cache.kind_words.clear();
            cache
                .kind_words
                .extend(kind_words.iter().map(|word| LiteralWord(u64::from(*word))));
            let index = KindDispatch {
                offsets: std::mem::take(&mut cache.kind_offsets),
                entries: std::mem::take(&mut cache.kind_entries),
            };
            let rebuilt = KindDispatch::from((program.matchers.as_ref(), kind_words, index));
            cache.kind_offsets = rebuilt.offsets;
            cache.kind_entries = rebuilt.entries;
        }
        Self {
            offsets: &cache.kind_offsets,
            entries: &cache.kind_entries,
        }
    }
}
