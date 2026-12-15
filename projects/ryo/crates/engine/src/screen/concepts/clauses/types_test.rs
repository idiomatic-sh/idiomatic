//! Tests for content-screen clause types and normalization.

use super::types::{ClauseAnswer, ClauseList, ClauseSpelling, FileClauseState, RawClause};
use crate::screen::concepts::clause_algebra::interface::ClauseAlgebra as _;
use crate::screen::concepts::clause_scratch::interface::ClauseScratch as _;
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
use std::sync::Arc;

#[test]
fn clause_list_normalizes_dedups_and_combines_union_branches() {
    let left_clause = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "k:alpha",
    ))])));
    let right_clause = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "k:beta",
    ))])));
    let mut list = ClauseList::singleton(left_clause.clone());
    list.push_clause(right_clause.clone());
    list.push_clause(left_clause.clone());
    assert_eq!(
        list.items.len(),
        2_usize,
        "duplicate clauses must be deduplicated during normalization"
    );

    let left_branch = ClauseList::singleton(left_clause);
    let right_branch = ClauseList::singleton(right_clause);
    let unioned = left_branch.either(&right_branch);
    assert_eq!(
        unioned.items.len(),
        1_usize,
        "union of two single-clause branches must form one disjunctive clause"
    );
    assert_eq!(
        unioned.items.first().map_or(0_usize, |item| item.0.len()),
        2_usize,
        "disjunctive clause must carry both branch alternatives"
    );
}

#[test]
fn file_clause_state_resets_answers_and_advances_stamp() {
    let mut state = FileClauseState::default();
    state.reset_file(Count::from(2_usize), Count::from(1_usize));
    let first_stamp = state.stamp;
    if let Some(slot) = state.shape_answers.first_mut() {
        *slot = ClauseAnswer::Missing;
    }
    state.reset_file(Count::from(2_usize), Count::from(1_usize));
    assert_ne!(
        state.stamp, first_stamp,
        "resetting for a new file must advance the stamp"
    );
    assert_eq!(
        state.shape_answers.first().copied(),
        Some(ClauseAnswer::Unknown),
        "resetting must clear cached clause answers"
    );
}
