//! Packing, decoding, appending, and origin-ID minting for compact column word representations.

use super::types::{ByteDelta, IntDelta, OriginId, ShortDelta, Words};
#[cfg(test)]
use super::types::{SequenceNumber, StoredWords, WordsId};
use crate::tables::constants::{NULL, NULL_WORD};
use core::hash::BuildHasher as _;
use ryo_table::table::types::CellWord;
#[cfg(test)]
use ryo_table::table::types::Count;
use std::collections::hash_map::RandomState;

/// Mints a fresh 128-bit random origin tag without process-global state.
#[must_use = "discarding the random origin id loses the minted scope tag"]
fn random_origin_id() -> OriginId {
    let state = RandomState::new();
    let low = u128::from(state.hash_one(0_u64));
    let high = u128::from(state.hash_one(1_u64));
    OriginId(low | (high << 64))
}

impl Default for OriginId {
    fn default() -> Self {
        random_origin_id()
    }
}

#[cfg(test)]
impl StoredWords {
    /// Pairs an encoded `Words` column with a fresh standalone `WordsId` (for isolated unit tests).
    #[must_use = "discarding the stored column drops its encoded words"]
    pub(crate) fn standalone(words: Words) -> Self {
        Self {
            id: WordsId {
                origin: random_origin_id(),
                seq: SequenceNumber(0),
            },
            words,
        }
    }
}

/// Upper bound of 1-byte delta range.
const MAX_BYTE_DELTA: u64 = 0xFF;
/// Upper bound of 2-byte delta range.
const MAX_SHORT_DELTA: u64 = 0xFFFF;
/// Upper bound of 4-byte delta range.
const MAX_INT_DELTA: u64 = 0xFFFF_FFFF;

impl From<Vec<CellWord>> for Words {
    /// Packs an owned word vector into the narrowest exact representation.
    /// When full width is required and `values` has exact capacity, transfers its buffer without copying.
    fn from(values: Vec<CellWord>) -> Self {
        if let Some(compact) = pack_narrow(&values) {
            return compact;
        }
        Words::Full(values.into_boxed_slice())
    }
}
impl From<&[CellWord]> for Words {
    /// Packs a borrowed word slice into the narrowest exact representation.
    fn from(values: &[CellWord]) -> Self {
        if let Some(compact) = pack_narrow(values) {
            return compact;
        }
        Words::Full(values.to_vec().into_boxed_slice())
    }
}
/// Attempts `Constant`, `Sequence`, `Byte`, `Short`, or `Int`; returns `None` when full 64-bit storage is needed.
fn pack_narrow(values: &[CellWord]) -> Option<Words> {
    let first = values.first().copied().map_or(NULL, u64::from);
    if values.iter().all(|&word| u64::from(word) == first) {
        return Some(Words::Constant(CellWord::from(first)));
    }
    if values
        .iter()
        .enumerate()
        .all(|(index, &word)| match u64::try_from(index) {
            Ok(offset) => first.checked_add(offset) == Some(u64::from(word)),
            Err(_) => false,
        })
    {
        return Some(Words::Sequence(CellWord::from(first)));
    }
    let (low, high) = values.iter().fold((first, first), |(low, high), &word| {
        let raw = u64::from(word);
        (low.min(raw), high.max(raw))
    });
    let span = high - low;
    let base = CellWord::from(low);
    if span <= MAX_BYTE_DELTA {
        let mut deltas = Vec::with_capacity(values.len());
        for &word in values {
            let Ok(delta) = u8::try_from(u64::from(word) - low) else {
                return None;
            };
            deltas.push(ByteDelta(delta));
        }
        return Some(Words::Byte(base, deltas.into_boxed_slice()));
    }
    if span <= MAX_SHORT_DELTA {
        let mut deltas = Vec::with_capacity(values.len());
        for &word in values {
            let Ok(delta) = u16::try_from(u64::from(word) - low) else {
                return None;
            };
            deltas.push(ShortDelta(delta));
        }
        return Some(Words::Short(base, deltas.into_boxed_slice()));
    }
    if span <= MAX_INT_DELTA {
        let mut deltas = Vec::with_capacity(values.len());
        for &word in values {
            let Ok(delta) = u32::try_from(u64::from(word) - low) else {
                return None;
            };
            deltas.push(IntDelta(delta));
        }
        return Some(Words::Int(base, deltas.into_boxed_slice()));
    }
    None
}

use super::types::{PackedCell, PackedPrefix};
impl From<PackedCell<'_>> for CellWord {
    /// Decodes the word at `row` from a packed column.
    #[inline]
    fn from(PackedCell(words, row): PackedCell<'_>) -> Self {
        let index = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        match words {
            Words::Constant(value) => *value,
            Words::Sequence(base) => {
                CellWord::from(u64::from(*base).wrapping_add(u64::from(u32::from(row))))
            }
            Words::Byte(base, deltas) => deltas.get(index).map_or(NULL_WORD, |delta| {
                CellWord::from(u64::from(*base).wrapping_add(u64::from(delta.0)))
            }),
            Words::Short(base, deltas) => deltas.get(index).map_or(NULL_WORD, |delta| {
                CellWord::from(u64::from(*base).wrapping_add(u64::from(delta.0)))
            }),
            Words::Int(base, deltas) => deltas.get(index).map_or(NULL_WORD, |delta| {
                CellWord::from(u64::from(*base).wrapping_add(u64::from(delta.0)))
            }),
            Words::Full(cells) => cells.get(index).copied().unwrap_or(NULL_WORD),
        }
    }
}
impl<'a> Extend<PackedPrefix<'a>> for Vec<CellWord> {
    /// Append whole packed runs without an intermediate vector.
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = PackedPrefix<'a>>,
    {
        let target = self;
        for PackedPrefix(words, rows) in iter {
            let count = usize::from(rows);
            match words {
                Words::Constant(value) => target.resize(target.len() + count, *value),
                Words::Sequence(base) => {
                    let origin = u64::from(*base);
                    target.extend((0..count).map(|index| {
                        let offset = u64::try_from(index).unwrap_or(u64::MAX);
                        CellWord::from(origin.wrapping_add(offset))
                    }));
                }
                Words::Byte(base, deltas) => {
                    let origin = u64::from(*base);
                    let emitted = deltas.len().min(count);
                    target.extend(
                        deltas
                            .iter()
                            .take(emitted)
                            .map(|&delta| CellWord::from(origin.wrapping_add(u64::from(delta.0)))),
                    );
                    target.resize(target.len() + count.saturating_sub(emitted), NULL_WORD);
                }
                Words::Short(base, deltas) => {
                    let origin = u64::from(*base);
                    let emitted = deltas.len().min(count);
                    target.extend(
                        deltas
                            .iter()
                            .take(emitted)
                            .map(|&delta| CellWord::from(origin.wrapping_add(u64::from(delta.0)))),
                    );
                    target.resize(target.len() + count.saturating_sub(emitted), NULL_WORD);
                }
                Words::Int(base, deltas) => {
                    let origin = u64::from(*base);
                    let emitted = deltas.len().min(count);
                    target.extend(
                        deltas
                            .iter()
                            .take(emitted)
                            .map(|&delta| CellWord::from(origin.wrapping_add(u64::from(delta.0)))),
                    );
                    target.resize(target.len() + count.saturating_sub(emitted), NULL_WORD);
                }
                Words::Full(cells) => {
                    let emitted = cells.len().min(count);
                    target.extend_from_slice(cells.get(..emitted).unwrap_or(cells));
                    target.resize(target.len() + count.saturating_sub(emitted), NULL_WORD);
                }
            }
        }
    }
}
#[cfg(test)]
impl Words {
    /// Returns the retained heap payload bytes of this packed column (used by tests verifying compaction).
    pub(crate) fn payload_bytes(&self) -> Count {
        let bytes = match self {
            Words::Constant(_) | Words::Sequence(_) => 0,
            Words::Byte(_, deltas) => deltas.len(),
            Words::Short(_, deltas) => deltas.len() * size_of::<ShortDelta>(),
            Words::Int(_, deltas) => deltas.len() * size_of::<IntDelta>(),
            Words::Full(cells) => cells.len() * size_of::<CellWord>(),
        };
        Count::from(bytes)
    }
}
use instrumentation::Instruments;

use super::interface::PackedWordsServicePort;

/// Choose a compact encoding for one immutable column.
pub(super) struct PackedWordsService<I>
where
    I: Instruments,
{
    /// Injected instruments.
    instruments: I,
}
impl<I> PackedWordsService<I>
where
    I: Instruments,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I> PackedWordsServicePort for PackedWordsService<I>
where
    I: Instruments,
{
    fn encode(&self, values: &[CellWord]) -> Words {
        self.instruments
            .measure(crate::tables::types::StorePoint::PackSlice.into(), || {
                Words::from(values)
            })
    }
}
