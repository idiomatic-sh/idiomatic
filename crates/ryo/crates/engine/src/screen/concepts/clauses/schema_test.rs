//! Tests for clause interning and requirement caching.

use super::schema::{intern_shape_clause, intern_word_clause};
use super::types::{ClauseSpelling, RawClause};
use rustc_hash::FxHashMap;
use ryo_symbols::FrozenDictionary;
use ryo_table::NameText;
use ryo_tree::Presence;
use std::collections::BTreeSet;
use std::sync::Arc;

#[test]
fn shape_and_word_clauses_deduplicate_and_flag_unknown_terms() {
    let mut shapes = Vec::new();
    let mut shape_dedup = FxHashMap::default();
    let kinds = [NameText::from("alpha")];
    let fields = [NameText::from("body")];
    let known = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "k:alpha",
    ))])));
    let id_first = intern_shape_clause(&known, &kinds, &fields, &mut shapes, &mut shape_dedup);
    let id_second = intern_shape_clause(&known, &kinds, &fields, &mut shapes, &mut shape_dedup);
    assert_eq!(
        id_first, id_second,
        "identical shape clauses must share one deduplicated ClauseId"
    );
    let unknown = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "k:missing",
    ))])));
    let id_unknown = intern_shape_clause(&unknown, &kinds, &fields, &mut shapes, &mut shape_dedup);
    assert_eq!(
        shapes.get(id_unknown.0).map(|clause| clause.has_unknown),
        Some(Presence::Present),
        "unresolved vocabulary term must mark has_unknown"
    );

    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut word_clauses = Vec::new();
    let mut word_dedup = FxHashMap::default();
    let raw_word = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "token",
    ))])));
    let w1 = intern_word_clause(&raw_word, &mut dict, &mut word_clauses, &mut word_dedup);
    let w2 = intern_word_clause(&raw_word, &mut dict, &mut word_clauses, &mut word_dedup);
    assert_eq!(
        w1, w2,
        "identical word clauses must share one deduplicated ClauseId"
    );
}
