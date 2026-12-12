//! Contract for hashing and storing key slots within a TOML document model.

use super::types::{Child, ChildKey, KeyDigestKind, KeyId, KeySlot, KeyText, NamedKey};
use ryo_language::Position;
use std::collections::HashMap;

/// Operations hashing decoded key text and updating key-to-child mappings.
pub(crate) trait KeySlots {
    /// The file-wide operation bound to a worker.
    type Reset<'i, I: ryo_language::Instruments + 'i>: ClearSlots;
    /// Borrow the requesting worker's kit for one document.
    fn reset<'i, I>(&self, instruments: &'i I) -> Self::Reset<'i, I>
    where
        I: ryo_language::Instruments;

    /// The hash of a key's text, as `how` hashes it.
    fn hashed(&self, how: KeyDigestKind, text: KeyText<'_>) -> KeyId;

    /// Says that the key of `slot` names `child`; the part that first said the key stays the one its text is compared with.
    fn put(
        &self,
        children: &mut HashMap<ChildKey, NamedKey>,
        slot: KeySlot,
        part: Position,
        child: Child,
    );
}

/// Release the bindings of one completed document.
pub(crate) trait ClearSlots {
    /// Drop each key while retaining the allocated table.
    fn clear(&self, children: &mut HashMap<ChildKey, NamedKey>);
}
