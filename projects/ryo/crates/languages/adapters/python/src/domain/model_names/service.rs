//! Intern Python names and project them into worker dictionaries.

use super::constants::{EMPTY_WORD, HASH_START, HASH_STEP, UNKNOWN_NAME};
use super::interface::ModelNames;
use super::types::{
    FactWords, FixedWords, KeyHasher, NameCode, NameEntry, NameHash, NameSlot, NameTable,
    NameWords, TextPlace,
};
use crate::domain::qualification::interface::BuiltinCatalog;
use crate::domain::unresolved_names::interface::UnresolvedNames;
use std::hash::Hasher;

use crate::domain::unresolved_names::types::Unresolved;

use crate::domain::qualification::types::Version;
use ryo_language::{
    Dictionary, FixedWord, Intern as _, Lookup as _, NameText, Offset, Symbol, TextBytes, TextId,
};

/// The hash of `text`, eight bytes at a time: the slot a name is looked for in. Codes are given in the order names are first
/// interned, so the hash places names and never numbers them.
fn hashed(text: NameText<'_>) -> NameHash {
    let bytes = <&str>::from(text).as_bytes();
    let mut hash = HASH_START.0 ^ u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let (chunks, rest) = bytes.as_chunks::<8>();
    for &word in chunks {
        hash = (hash ^ u64::from_le_bytes(word)).wrapping_mul(HASH_STEP.0);
        hash ^= hash >> 32_i32;
    }
    if !rest.is_empty() {
        let mut word = [0_u8; 8];
        if let Some(head) = word.get_mut(..rest.len()) {
            head.copy_from_slice(rest);
        }
        hash = (hash ^ u64::from_le_bytes(word)).wrapping_mul(HASH_STEP.0);
    }
    hash ^= hash >> 29_i32;
    hash = hash.wrapping_mul(HASH_STEP.0);
    NameHash(hash ^ (hash >> 32))
}

/// The text of the entry `entry`.
fn entry_text<'a>(table: &'a NameTable, entry: &NameEntry) -> NameText<'a> {
    let start = usize::try_from(u32::from(entry.start)).unwrap_or(usize::MAX);
    let end = usize::try_from(u32::from(entry.end)).unwrap_or(usize::MAX);
    NameText::from(table.texts.0.get(start..end).unwrap_or_default())
}

/// The code of `text`, whose hash is `hash`, if the table holds it.
fn found(table: &NameTable, text: NameText<'_>, hash: NameHash) -> Option<NameCode> {
    let mask = table.slots.len().checked_sub(1)?;
    let mut place = usize::try_from(hash.0).unwrap_or(usize::MAX) & mask;
    loop {
        let slot = table.slots.get(place)?;
        let code = NameCode(slot.0.checked_sub(1)?);
        let entry = table.entries.get(usize::from(code))?;
        if entry.hash == hash && entry_text(table, entry) == text {
            return Some(code);
        }
        place = place.wrapping_add(1) & mask;
    }
}

/// Places the entry `code` in the first free slot from its hash on.
fn place(table: &mut NameTable, code: NameCode, hash: NameHash) {
    let Some(mask) = table.slots.len().checked_sub(1) else {
        return;
    };
    let mut place = usize::try_from(hash.0).unwrap_or(usize::MAX) & mask;
    while let Some(slot) = table.slots.get_mut(place) {
        if slot.0 == 0 {
            *slot = NameSlot(code.0.saturating_add(1));
            return;
        }
        place = place.wrapping_add(1) & mask;
    }
}

/// Doubles the slots when the entries fill half of them, and places every entry again.
fn grow(table: &mut NameTable) {
    if table.entries.len().saturating_mul(2) < table.slots.len() {
        return;
    }
    let wanted = table.slots.len().saturating_mul(2).max(64);
    table.slots.clear();
    table.slots.resize(wanted, NameSlot(0));
    for number in 0..table.entries.len() {
        if let Some(entry) = table.entries.get(number).copied() {
            place(
                table,
                NameCode(u32::try_from(number).unwrap_or(u32::MAX)),
                entry.hash,
            );
        }
    }
}

/// File interning and dictionary projection for the linked vocabulary.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ModelNamesService<Q, U, I> {
    /// Builtin introduction versions.
    catalog: Q,
    /// Wildcard import symbols.
    unresolved: U,
    /// Recorder for vocabulary batches.
    instruments: I,
}
impl<Q: BuiltinCatalog, U: UnresolvedNames, I: ryo_language::Instruments>
    ModelNamesService<Q, U, I>
{
    /// Select builtin and unresolved-name policies at the provider root.
    #[must_use = "returns the bound name policy"]
    pub(crate) const fn new(catalog: Q, unresolved: U, instruments: I) -> Self {
        Self {
            catalog,
            unresolved,
            instruments,
        }
    }
}
impl<
    Q: BuiltinCatalog + Clone + Send + Sync,
    U: UnresolvedNames + Clone + Send + Sync,
    I: ryo_language::Instruments,
> ModelNames for ModelNamesService<Q, U, I>
{
    type Batch = super::types::NameBatch<Self, I>;
    fn batch(&self) -> Self::Batch {
        super::types::NameBatch {
            names: self.clone(),
            instruments: self.instruments.clone(),
        }
    }

    fn text_of<'a>(&self, table: &'a NameTable, code: NameCode) -> Option<NameText<'a>> {
        if code >= UNKNOWN_NAME {
            return None;
        }
        table
            .entries
            .get(usize::from(code))
            .map(|entry| entry_text(table, entry))
    }

    fn builtin_of(&self, table: &NameTable, code: NameCode) -> Option<Version> {
        let entry = table.entries.get(usize::from(code))?;
        entry.builtin
    }

    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol {
        let id = words.intern(TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }

    fn name_word(
        &self,
        names: &NameTable,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut NameWords,
        code: NameCode,
    ) -> Symbol {
        let Some(text) = self.text_of(names, code) else {
            return self.unresolved.unknown(Unresolved::WildcardImport);
        };
        if let Some(Some(found)) = known.0.get(usize::from(code))
            && <&[u8]>::from(words.text(TextId::from(u32::from(*found))))
                == <&str>::from(text).as_bytes()
        {
            return *found;
        }
        let found = self.word(words, text);
        if known.0.len() < names.entries.len() {
            known.0.resize(names.entries.len(), None);
        }
        if let Some(slot) = known.0.get_mut(usize::from(code)) {
            *slot = Some(found);
        }
        found
    }

    fn fixed_word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FixedWords,
        text: NameText<'static>,
    ) -> Symbol {
        let raw = <&str>::from(text);
        if raw.is_empty() {
            return EMPTY_WORD;
        }
        let place = TextPlace(text);
        let held = if let Some(found) = known.held.get(&place) {
            *found
        } else {
            let handle = known
                .declared
                .iter()
                .position(|each| *each == text)
                .map(|at| FixedWord::from(u32::try_from(at).unwrap_or(u32::MAX)));
            let _new = known.held.insert(place, handle);
            handle
        };
        match held {
            Some(handle) => {
                let candidate = TextId::from(u32::from(handle).saturating_add(1_u32));
                if <&[u8]>::from(words.text(candidate)) == raw.as_bytes() {
                    return Symbol::from(u32::from(candidate));
                }
                self.word(words, text)
            }
            None => self.word(words, text),
        }
    }

    fn clear_words(&self, known: &mut FactWords) {
        known.names.0.clear();
    }
}

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u64(u64::from(*byte));
        }
    }

    fn write_u32(&mut self, i: u32) {
        self.write_u64(u64::from(i));
    }

    fn write_usize(&mut self, i: usize) {
        self.write_u64(u64::try_from(i).unwrap_or(u64::MAX));
    }

    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl<S: ModelNames, I: ryo_language::Instruments> super::interface::BatchNames
    for super::types::NameBatch<S, I>
{
    fn fixed_words<const N: usize>(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FixedWords,
        names: [NameText<'static>; N],
    ) -> [Symbol; N] {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NameBatch.fixed_words)
            )));
        let dictionary = &self.names;
        let symbols = names.map(|name| dictionary.fixed_word(words, known, name));
        self.instruments.leave(mark, &[]);
        symbols
    }
}

impl<Q: BuiltinCatalog, U, I> super::interface::InternNames for ModelNamesService<Q, U, I> {
    fn intern(&self, table: &mut NameTable, text: NameText<'_>) -> NameCode {
        let hash = hashed(text);
        if let Some(code) = found(table, text, hash) {
            return code;
        }
        grow(table);
        let code = NameCode(u32::try_from(table.entries.len()).unwrap_or(u32::MAX));
        let start = Offset::from(u32::try_from(table.texts.0.len()).unwrap_or(u32::MAX));
        table.texts.0.push_str(<&str>::from(text));
        table.entries.push(NameEntry {
            start,
            end: Offset::from(u32::try_from(table.texts.0.len()).unwrap_or(u32::MAX)),
            hash,
            builtin: self.catalog.builtin_named(text),
        });
        place(table, code, hash);
        code
    }
}

impl<Q, U, I> super::interface::FindName for ModelNamesService<Q, U, I> {
    fn find(&self, table: &NameTable, text: NameText<'_>) -> Option<NameCode> {
        found(table, text, hashed(text))
    }
}

impl<N: ModelNames> crate::domain::qualification::interface::BuiltinNames for N {
    type Cache = FixedWords;

    fn builtin_word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        held: &mut Self::Cache,
        name: NameText<'static>,
    ) -> Symbol {
        self.fixed_word(words, held, name)
    }
}
