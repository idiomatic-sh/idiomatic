//! Compact IDs, wide counts and zero-copy byte conversions.

use super::service::count_from_le_bytes;
use super::types::{TextBytes, TextId};

#[test]
fn text_count_round_trip() {
    assert_eq!(
        u64::from(count_from_le_bytes((1_u64 << 32_u32).to_le_bytes())),
        1_u64 << 32_u32
    );
}

#[test]
fn text_id_round_trip() {
    assert_eq!(u32::from(TextId::from(u32::MAX)), u32::MAX);
}

#[test]
fn text_bytes_round_trip() {
    let bytes = b"arbitrary\xff".as_slice();
    let back: &[u8] = TextBytes::from(bytes).into();
    assert!(core::ptr::eq(bytes, back));
}

#[test]
fn frozen_is_send_and_sync_dictionary_is_send() {
    use crate::{Dictionary, FrozenDictionary};
    fn shared<T>()
    where
        T: Send + Sync,
    {
    }
    fn moved<T>()
    where
        T: Send,
    {
    }
    shared::<FrozenDictionary>();
    moved::<Dictionary>();
}
