//! Contract for hashing and storing key slots within a TOML document model.

use super::types::{Child, ChildKeyMap, KeyDigestKind, KeyId, KeySlot, KeyText};
use ryo_language::Position;

/// Operations hashing decoded key text and updating key-to-child mappings.
pub(crate) trait KeySlotsServicePort {
    /// The hash of a key's text, as `how` hashes it.
    fn hashed(&self, how: KeyDigestKind, text: KeyText<'_>) -> KeyId;

    /// Says that the key of `slot` names `child`; the part that first said the key stays the one its text is compared with.
    fn put(&self, children: &mut ChildKeyMap, slot: KeySlot, part: Position, child: Child);

    /// Drop each key while retaining the allocated table.
    fn clear(&self, children: &mut ChildKeyMap);
}
