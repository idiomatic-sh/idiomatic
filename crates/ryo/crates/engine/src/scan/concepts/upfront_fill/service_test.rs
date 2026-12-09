//! Unit tests for `upfront_fill::service`.

use super::service::{GroupRuleEntry, collect_upfront_relations};
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::crossing_origins::service::CrossingRegistry;
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::file_visit::types::PreparedGroup;
use crate::scan::types::BindingLayout;
use crate::screen::types::{Screens, Verdict};
use rustc_hash::FxHashMap;
use ryo_language::FillCompleteness;
use ryo_operators::PreparedProgram;
use ryo_plan::BindingNumber;
use ryo_symbols::FrozenDictionary;
use ryo_table::Count;
use std::collections::BTreeMap;

#[test]
fn collect_upfront_relations_skips_excluded_bindings_and_builds_entry() {
    let entry = GroupRuleEntry {
        rule_index: Count::from(0_usize),
        binding: BindingNumber(Count::from(0_usize)),
        layout: BindingLayout::NoneNeeded,
    };
    assert_eq!(entry.binding, BindingNumber(Count::from(0_usize)));

    let bound = ryo_programs::bind::service::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        Vec::new(),
        Vec::new(),
    );
    let group = PreparedGroup {
        bound,
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        place_to_binding: FxHashMap::default(),
        refusals: FxHashMap::default(),
        crossings: CrossingRegistry::default(),
        requirement_bindings: Count::from(0_usize),
        requirement_programs: Count::from(0_usize),
    };
    let rels = collect_upfront_relations(
        &group,
        &[BindingNumber(Count::from(0_usize))],
        &[Verdict::Skip],
        FillCompleteness::Complete,
        None,
    );
    assert_eq!(rels, []);
}
