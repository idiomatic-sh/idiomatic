//! Implementation of `KeySlots`: how the pass knows a key of a document again. A key is found by the hash of its text and is the same key only
//! when its text is the same, compared in place in the file or in what the library decoded: a key of the same hash and another text
//! takes the next probe. The pass keeps no copy of a key, and allocates nothing once its tables have room.

use super::interface::KeySlots;
use super::types::{Child, ChildKey, KeyDigestKind, KeyId, KeySlot, KeyText, NamedKey};
use ryo_language::Position;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

/// Stateless service implementing `KeySlots`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct KeySlotsService;

impl KeySlots for KeySlotsService {
    fn hashed(&self, how: KeyDigestKind, text: KeyText<'_>) -> KeyId {
        match how {
            KeyDigestKind::Standard => {
                let mut hasher = DefaultHasher::new();
                text.hash(&mut hasher);
                KeyId(hasher.finish())
            }
        }
    }

    fn put(
        &self,
        children: &mut HashMap<ChildKey, NamedKey>,
        slot: KeySlot,
        part: Position,
        child: Child,
    ) {
        let at = children.get(&slot.key).map_or(part, |named| named.at);
        // What the key named before is replaced: the key now names `child`, at the part that first said it.
        let _: Option<NamedKey> = children.insert(slot.key, NamedKey { at, child });
    }
}
