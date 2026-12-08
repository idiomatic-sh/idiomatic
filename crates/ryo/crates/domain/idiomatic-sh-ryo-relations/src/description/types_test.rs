//! Representation boundaries used by the description contract.
use super::types::HostRelationName;
#[test]
fn an_owned_host_name_keeps_its_original_buffer() {
    let original = String::from("user-events");
    let bytes = original.as_ptr();
    let name = HostRelationName::from(original);
    assert_eq!(name.as_ref(), "user-events");
    let restored = String::from(name);
    assert_eq!(restored.as_ptr(), bytes);
}
