//! The empty collection has no engine requirements.
use super::types::Languages;

#[test]
fn empty_registry_clones_without_engine_instances() {
    let languages = Languages::<(), ()>::default();
    assert!(languages.clone().0.is_empty());
}
