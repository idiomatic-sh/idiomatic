//! Behavioral proofs for [`CacheDiscardAdapter`].

use super::adapter::CacheDiscardAdapter;
use crate::outbound::cache::factory::discard as discard_factory;
use crate::outbound::cache::fixtures::contract::check;
use crate::outbound::cache::fixtures::fake::NoopInstruments;
use crate::outbound::cache::interface::CachePort as _;
use crate::outbound::cache::types::{Kept, KeptEntry, KeptKey, KeptRecord, KeptScope};
use std::collections::BTreeMap;

#[test]
fn passes_contract_and_reads_empty_after_keep() {
    let adapter = CacheDiscardAdapter::new(NoopInstruments);
    check(&adapter);

    let built = discard_factory(NoopInstruments);
    let kept = Kept {
        scopes: vec![KeptEntry {
            key: KeptKey([9_u8; 16]),
            scope: KeptScope {
                whole: KeptRecord::from(vec![1_u8, 2_u8]),
                files: BTreeMap::new(),
            },
        }],
    };
    built.keep(&kept).expect("discard keep succeeds");
    assert_eq!(
        built.read().expect("discard read succeeds"),
        Kept::default()
    );
}
