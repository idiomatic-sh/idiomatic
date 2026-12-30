//! Shared contract proof for `CacheFake`.

use super::CacheFake;
use crate::outbound::cache::interface::CacheOutboundPort as _;
use crate::outbound::cache::types::{
    CacheDomainBounds, CacheKindLimit, CacheOpenRequest, CacheOpenStatus, CacheProgramDigest,
    CacheRuleLimit,
};

#[test]
fn passes_cache_outbound_contract() {
    let fake = CacheFake::enabled();
    crate::outbound::cache::fixtures::contract::check(&fake);
    let disabled = CacheFake::disabled();
    let opened = match disabled.open_batch(CacheOpenRequest {
        fingerprint: CacheProgramDigest([0_u8; 32]),
        domain: CacheDomainBounds {
            rule_count: CacheRuleLimit(1_usize),
            kind_count: CacheKindLimit(1_usize),
        },
    }) {
        Ok(opened) => opened,
        Err(err) => panic!("disabled cache open failed: {err}"),
    };
    assert_eq!(opened.status, CacheOpenStatus::Disabled);
}
