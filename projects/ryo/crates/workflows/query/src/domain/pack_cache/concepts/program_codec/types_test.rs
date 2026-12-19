//! Reject corrupt admission tags before attempting domain restore.
use super::super::super::types::PackDecodeFault;
use super::super::pack_wire::types::WireTag;
use super::service;
use super::types::AdmissionTags;

#[test]
fn every_admission_flag_accepts_only_binary_tags() {
    for index in 0..4 {
        for value in 0..=u8::MAX {
            let mut tags = [WireTag(0); 4];
            tags[index] = WireTag(value);
            let result = service::test_decode_admission_tags(AdmissionTags(tags));
            if value < 2 {
                assert_eq!(AdmissionTags::from(result.expect("binary flags")).0, tags);
            } else {
                assert!(matches!(result, Err(PackDecodeFault::InvalidPayload)));
            }
        }
    }
}
