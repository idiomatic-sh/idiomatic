//! Behavioral proofs for `CacheDiscardAdapter`.
use crate::outbound::cache::fixtures::fake::NoopInstruments;
use crate::outbound::cache::interface::CacheOutboundPort as _;
use crate::outbound::cache::types::{Kept, KeptEntry, KeptKey, KeptRecord, KeptScope};

#[test]
fn passes_contract_and_reads_empty_after_keep() {
    let adapter = super::factory::new(NoopInstruments);
    crate::outbound::cache::fixtures::contract::check(&adapter);

    let kept = Kept {
        scopes: vec![KeptEntry {
            key: KeptKey([9_u8; 16]),
            scope: KeptScope {
                whole: KeptRecord::from(vec![1_u8, 2_u8]),
            },
        }],
    };
    adapter.keep(&kept).expect("discard keep succeeds");
    assert_eq!(
        adapter.read().expect("discard read succeeds"),
        Kept::default()
    );
}
