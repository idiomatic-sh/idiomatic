//! Unit tests for partition data types: [`KeyBytes`] and [`PartitionedRule`].
use super::service;
use super::service::bytes;
use super::types::{KeyBytes, RuleCut, RuleSlice};
use ryo_operators::StepScope;
use ryo_symbols::lookup::types::TextBytes;

#[test]
fn key_bytes_round_trip_and_order_lexicographically() {
    let alpha = KeyBytes::from(TextBytes::from(b"alpha".as_slice()));
    let beta = KeyBytes::from(TextBytes::from(b"beta".as_slice()));
    assert_eq!(<&[u8]>::from(bytes(&alpha)), b"alpha");
    assert_eq!(<&[u8]>::from(bytes(&beta)), b"beta");
    assert!(alpha < beta);
    assert_eq!(alpha, KeyBytes::from(TextBytes::from(b"alpha".as_slice())));
}

#[test]
fn partitioned_rule_preserves_cut_slice_and_scopes() {
    let scopes = vec![StepScope::PerFile, StepScope::CrossFile];
    let rule = service::partitioned_rule(RuleCut::FileLocal, RuleSlice::Unsliced, scopes.clone());
    assert!(matches!(rule.as_ref().cut, RuleCut::FileLocal));
    assert_eq!(rule.as_ref().slice, RuleSlice::Unsliced);
    assert_eq!(rule.as_ref().scopes, scopes);
}
