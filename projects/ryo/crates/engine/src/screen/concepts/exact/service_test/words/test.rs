//! Derive plain final segments while rejecting ambiguous suffixes.
use crate::screen::concepts::clauses::types::{ClauseSpelling, RawClause};
use crate::screen::concepts::rule_clauses::interface::WordClausesServicePort;
use instrumentation::Off;
use ryo_language::connection::concepts::vocabulary::types::SegmentSeparator;
use ryo_language::connection::concepts::vocabulary::types::Spelling;
use ryo_relations::CatalogService;
use ryo_symbols::{
    intern::interface::InternServicePort as _,
    lookup::types::{FrozenDictionary, TextBytes},
};
use std::{collections::BTreeSet, sync::Arc};
#[test]
fn words_follow_the_configured_catalog() {
    check(&super::super::super::factory::new(
        CatalogService,
        crate::scan::service_test::test_catalog(),
        Off,
    ));
}
fn check(service: &impl WordClausesServicePort) {
    let dictionary = ryo_symbols::factory::new(Off);
    let mut layer = dictionary.layer(&FrozenDictionary::default());
    let word = dictionary.reserve(&mut layer, TextBytes::from(b"owner.item".as_slice()));
    let ambiguous = dictionary.reserve(&mut layer, TextBytes::from(b"item".as_slice()));
    let symbols = dictionary.freeze(layer);
    let sep = SegmentSeparator::DOT;
    let value = Some(RawClause(Arc::new(BTreeSet::from([ClauseSpelling(
        "item".into(),
    )]))));
    assert_eq!(
        Option::from(service.plain_spelled_clause(&symbols, &[word], Spelling::LastSegment(sep))),
        value
    );
    assert_eq!(
        Option::from(service.ends_with_last_segment_clause(&symbols, &[word], sep)),
        value
    );
    assert_eq!(
        Option::from(service.ends_with_last_segment_clause(&symbols, &[ambiguous], sep)),
        None
    );
}
