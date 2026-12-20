//! Distinct clause identities share the dictionary selected by the caller.
use super::interface::ClauseBindingServicePort;
use crate::scan::service_test;
use crate::screen::concepts::clauses::types::BoundShapeClauses;
use crate::screen::concepts::clauses::types::BoundWordClauses;
use crate::screen::concepts::clauses::types::ShapeClauseDedup;
use crate::screen::concepts::clauses::types::WordClauseDedup;
use crate::screen::concepts::clauses::types::{ClauseSpelling, RawClause, WordClauseOrigin};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::Presence;
use std::collections::BTreeSet;
use std::sync::Arc;

#[test]
fn shape_and_word_clauses_deduplicate_and_flag_unknown_terms() {
    check(&super::factory::new(service_test::dictionaries(Off), Off));
}
fn check(binder: &impl ClauseBindingServicePort) {
    let mut shapes = BoundShapeClauses::default();
    let mut shape_dedup = ShapeClauseDedup::default();
    let (kinds, fields) = ([NameText::from("alpha")], [NameText::from("body")]);
    let known = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "k:alpha",
    ))])));
    let id_first =
        binder.intern_shape_clause(&known, &kinds, &fields, &mut shapes, &mut shape_dedup);
    let id_second =
        binder.intern_shape_clause(&known, &kinds, &fields, &mut shapes, &mut shape_dedup);
    assert_eq!(
        id_first, id_second,
        "identical shape clauses must share one deduplicated ClauseId"
    );
    let unknown = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "k:missing",
    ))])));
    let id_unknown =
        binder.intern_shape_clause(&unknown, &kinds, &fields, &mut shapes, &mut shape_dedup);
    assert_eq!(
        shapes.0.get(id_unknown.0).map(|clause| clause.has_unknown),
        Some(Presence::Present)
    );

    let mut dict = service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let (mut word_clauses, mut word_dedup) =
        (BoundWordClauses::default(), WordClauseDedup::default());
    let raw_word = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "token",
    ))])));

    let w1 = binder.intern_word_clause(
        &raw_word,
        WordClauseOrigin::SourceText,
        &mut dict,
        &mut word_clauses,
        &mut word_dedup,
    );
    let w2 = binder.intern_word_clause(
        &raw_word,
        WordClauseOrigin::SourceText,
        &mut dict,
        &mut word_clauses,
        &mut word_dedup,
    );
    assert_eq!(
        w1, w2,
        "identical word clauses must share one deduplicated ClauseId"
    );
}
