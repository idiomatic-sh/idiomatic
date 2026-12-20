//! The `names` service of the model: free functions named by verb over the names of one file, with no IO and no ports.
use super::constants::{EMPTY_WORD, HASH_START, HASH_STEP, UNKNOWN_NAME};
use super::interface::{
    FindNameServicePort, InternNamesServicePort, ModelNamesServicePort, NameBatchServicePort,
};
use super::types::{
    BuiltinVersion, FactWords, FixedWords, FoundName, KeyHasher, NameCode, NameEntry, NameHash,
    NameSlot, NameSpelling, NameTable, NameWords, TextPlace,
};
use crate::domain::qualification::constants::BUILTINS;
use crate::domain::unresolved_names::interface::UnresolvedNamesServicePort;
use crate::domain::unresolved_names::types::Unresolved;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::author::types::FixedWord;
use std::hash::Hasher;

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
                NameCode(ryo_language::Count::from(number).ordinal()),
                entry.hash,
            );
        }
    }
}

impl<I: Instruments, D: Dictionaries, U: UnresolvedNamesServicePort + Clone + Send + Sync + 'static>
    ModelNamesServicePort for ModelNamesService<I, D, U>
{
    fn text_of<'a>(&self, table: &'a NameTable, code: NameCode) -> NameSpelling<'a> {
        if code >= UNKNOWN_NAME {
            return NameSpelling::Unnamed;
        }
        NameSpelling::from(
            table
                .entries
                .get(usize::from(code))
                .map(|entry| entry_text(table, entry)),
        )
    }

    fn builtin_of(&self, table: &NameTable, code: NameCode) -> BuiltinVersion {
        BuiltinVersion::from(
            table
                .entries
                .get(usize::from(code))
                .and_then(|entry| entry.builtin),
        )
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

/// The worker's measured projection of the model names vocabulary.
#[derive(Clone)]
pub(super) struct ModelNamesService<I, D, U> {
    /// The vocabulary for unresolvable names.
    unknowns: U,
    /// Worker dictionary operations.
    dictionaries: D,
    /// Recorder selected at worker construction.
    instruments: I,
}

impl<I: Instruments, D, U> ModelNamesService<I, D, U> {
    /// Bind the selected collaborators and recorder for this worker.
    pub(super) const fn new(instruments: I, dictionaries: D, unknowns: U) -> Self {
        Self {
            unknowns,
            dictionaries,
            instruments,
        }
    }
}

impl<I: Instruments, D: Dictionaries, U: UnresolvedNamesServicePort + Clone + Send + Sync + 'static>
    NameBatchServicePort for ModelNamesService<I, D, U>
{
    fn unknown(&self, reason: Unresolved) -> Symbol {
        self.unknowns.unknown(reason)
    }
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
        let id = self
            .dictionaries
            .intern(words, TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }

    fn name_word(
        &self,
        names: &NameTable,
        words: &mut Dictionary,
        known: &mut NameWords,
        code: NameCode,
    ) -> Symbol {
        let NameSpelling::Text(text) = self.text_of(names, code) else {
            return self.unknown(Unresolved::WildcardImport);
        };
        if let Some(Some(found)) = known.0.get(usize::from(code))
            && <&[u8]>::from(
                self.dictionaries
                    .text(&*words, TextId::from(u32::from(*found))),
            ) == <&str>::from(text).as_bytes()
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
        words: &mut Dictionary,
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
                .map(|at| FixedWord::from(ryo_language::Count::from(at).ordinal()));
            let _new = known.held.insert(place, handle);
            handle
        };
        match held {
            Some(handle) => {
                let candidate = TextId::from(u32::from(handle).saturating_add(1_u32));
                if <&[u8]>::from(self.dictionaries.text(&*words, candidate)) == raw.as_bytes() {
                    return Symbol::from(u32::from(candidate));
                }
                self.word(words, text)
            }
            None => self.word(words, text),
        }
    }

    fn fixed_words<const N: usize>(
        &self,
        words: &mut Dictionary,
        known: &mut FixedWords,
        names: [NameText<'static>; N],
    ) -> [Symbol; N] {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NameBatch.fixed_words)
        )));
        let symbols = names.map(|name| self.fixed_word(words, known, name));
        self.instruments.leave(mark, &[]);
        symbols
    }
}

impl<I: Instruments, D: Dictionaries, U: UnresolvedNamesServicePort + Clone + Send + Sync + 'static>
    InternNamesServicePort for ModelNamesService<I, D, U>
{
    fn intern(&self, table: &mut NameTable, text: NameText<'_>) -> NameCode {
        let hash = hashed(text);
        if let Some(code) = found(table, text, hash) {
            return code;
        }
        grow(table);
        let code = NameCode(ryo_language::Count::from(table.entries.len()).ordinal());
        let start = Offset::from(ryo_language::Count::from(table.texts.0.len()).ordinal());
        table.texts.0.push_str(<&str>::from(text));
        table.entries.push(NameEntry {
            start,
            end: Offset::from(ryo_language::Count::from(table.texts.0.len()).ordinal()),
            hash,
            builtin: BUILTINS
                .get(
                    BUILTINS.partition_point(|entry| <&str>::from(entry.name) < <&str>::from(text)),
                )
                .filter(|entry| entry.name == text)
                .map(|entry| entry.since),
        });
        place(table, code, hash);
        code
    }
}

impl<I: Instruments, D: Dictionaries, U: UnresolvedNamesServicePort + Clone + Send + Sync + 'static>
    FindNameServicePort for ModelNamesService<I, D, U>
{
    fn find(&self, table: &NameTable, text: NameText<'_>) -> FoundName {
        FoundName::from(found(table, text, hashed(text)))
    }
}
