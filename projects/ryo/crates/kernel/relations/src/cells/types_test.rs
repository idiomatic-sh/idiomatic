//! Representation boundaries used by the cells contract.
use super::types::{FileId, Integer, NodeId, PlaceNumber, TextHash, WorkerNumber};
#[test]
fn identifiers_and_words_keep_their_full_width() {
    assert_eq!(u32::from(FileId::from(u32::MAX)), u32::MAX);
    assert_eq!(i64::from(Integer::from(i64::MIN)), i64::MIN);
    assert_eq!(u64::from(NodeId::from(u64::MAX)), u64::MAX);
    assert_eq!(u32::from(PlaceNumber::from(u32::MAX)), u32::MAX);
    assert_eq!(u64::from(TextHash::from(u64::MAX)), u64::MAX);
    assert_eq!(u32::from(WorkerNumber::from(u32::MAX)), u32::MAX);
}

#[test]
fn measured_value_layout_stays_compact() {
    assert_eq!(size_of::<super::types::Value>(), 16);
}
