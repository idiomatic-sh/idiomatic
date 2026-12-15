//! Contract and fault-injection proofs for [`CacheFake`].
use super::super::super::errors::CacheError;
use super::super::super::interface::CacheOutboundPort as _;
use super::super::super::types::{CacheDirectory, CacheFailure, Kept};
use super::CacheFake;
use std::path::PathBuf;

#[test]
fn passes_contract_and_retaining_suite() {
    crate::outbound::cache::fixtures::contract::check(&CacheFake::new());
    crate::outbound::cache::fixtures::contract::check_retaining(&CacheFake::new());
}

#[test]
fn fault_injection_returns_configured_cache_errors() {
    let dir = CacheDirectory(PathBuf::from("cache-test-dir"));
    let unreadable = CacheFake::failing_read(CacheError::Unreadable {
        directory: dir.clone(),
        reason: CacheFailure::from("denied"),
    });
    assert!(matches!(
        unreadable.read(),
        Err(CacheError::Unreadable { .. })
    ));

    let unwritable = CacheFake::failing_keep(CacheError::Unwritable {
        directory: dir,
        reason: CacheFailure::from("disk full"),
    });
    assert!(matches!(
        unwritable.keep(&Kept::default()),
        Err(CacheError::Unwritable { .. })
    ));
    assert_eq!(unwritable.keep_calls(), 1_usize);

    let unidentified = CacheFake::failing_read(CacheError::Unidentified {
        reason: CacheFailure::from("no exe"),
    });
    assert!(matches!(
        unidentified.read(),
        Err(CacheError::Unidentified { .. })
    ));
}
