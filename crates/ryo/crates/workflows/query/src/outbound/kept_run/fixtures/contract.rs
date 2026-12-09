//! Shared behavioral contract every `kept_run` adapter and fake must pass.

use super::super::interface::{KeptCall as _, KeptRunPort};
use super::super::types::{KeptLookup, ScopeChange, ScopeIndex};
use crate::outbound::cache::types::{KeptKey, KeptRecord, KeptScope};
use std::collections::BTreeMap;

/// Verifies the baseline `KeptRunPort` contract honored by both `off` and retaining adapters.
pub(crate) fn check(adapter: &impl KeptRunPort) {
    let scope_key = KeptKey([3_u8; 16]);
    let file_key = KeptKey([4_u8; 16]);
    let whole_record = KeptRecord::from(vec![1_u8, 2_u8, 3_u8]);
    let file_record = KeptRecord::from(vec![4_u8, 5_u8]);

    let first_call = adapter.lookup().expect("initial lookup succeeds");
    assert_eq!(first_call.find(&scope_key), KeptLookup::Miss);
    assert_eq!(
        first_call.find_file(&scope_key, &file_key),
        KeptLookup::Miss
    );

    let mut files = BTreeMap::new();
    let _prev = files.insert(file_key, file_record.clone());
    let change = ScopeChange {
        index: ScopeIndex::from(0_usize),
        key: scope_key,
        scope: KeptScope {
            whole: whole_record.clone(),
            files,
        },
    };
    adapter
        .keep(first_call, |out| out.push(change.clone()))
        .expect("keep succeeds");

    let second_call = adapter.lookup().expect("second lookup succeeds");
    match second_call.find(&scope_key) {
        KeptLookup::Hit(record) => {
            assert_eq!(record, whole_record);
            assert_eq!(
                second_call.find_file(&scope_key, &file_key),
                KeptLookup::Hit(file_record)
            );
        }
        KeptLookup::Miss => {
            assert_eq!(
                second_call.find_file(&scope_key, &file_key),
                KeptLookup::Miss
            );
        }
    }
    adapter
        .keep(second_call, |_out| {})
        .expect("noop keep succeeds");
}

/// Verifies full cross-call retention for retaining `KeptRunPort` adapters and fakes.
pub(crate) fn check_retaining(adapter: &impl KeptRunPort) {
    let scope_key = KeptKey([31_u8; 16]);
    let file_key = KeptKey([32_u8; 16]);
    let missing_file = KeptKey([33_u8; 16]);
    let whole_record = KeptRecord::from(vec![7_u8, 8_u8]);
    let file_record = KeptRecord::from(vec![9_u8, 10_u8]);

    let call = adapter.lookup().expect("lookup succeeds");
    let mut files = BTreeMap::new();
    let _prev = files.insert(file_key, file_record.clone());
    let change = ScopeChange {
        index: ScopeIndex::from(0_usize),
        key: scope_key,
        scope: KeptScope {
            whole: whole_record.clone(),
            files,
        },
    };
    adapter
        .keep(call, |out| out.push(change.clone()))
        .expect("keep publishes scope");

    let next = adapter.lookup().expect("replay lookup succeeds");
    assert_eq!(next.find(&scope_key), KeptLookup::Hit(whole_record));
    assert_eq!(
        next.find_file(&scope_key, &file_key),
        KeptLookup::Hit(file_record)
    );
    assert_eq!(next.find_file(&scope_key, &missing_file), KeptLookup::Miss);
    adapter.keep(next, |_out| {}).expect("empty keep succeeds");
}
