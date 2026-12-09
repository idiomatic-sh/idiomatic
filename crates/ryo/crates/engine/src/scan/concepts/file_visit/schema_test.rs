//! Unit tests for `file_visit::schema` demand resolution and refusal recording.

use super::schema::compute_file_demand;
use super::types::{CatalogSnapshot, FrozenScan, FrozenScanState, GroupKey, PreparedGroup};
use crate::scan::concepts::answers::types::{AbsentWord, RowKeeping};
use crate::scan::concepts::crossing_origins::service::CrossingRegistry;
use crate::scan::concepts::evaluation::schema::apply_scoped_lazy_failures;
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::outcomes::types::{
    BindingPlace, FileAnswers, OpenCounters, RuleAnswer, RuleOutcome,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, FileLanguage, RequestPlace, ScanBinding, Selection,
    SyntaxGate,
};
use crate::screen::types::Screens;
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::{PlanNodeId, PreparedProgram, RuleOrdinal};
use ryo_plan::{BindingNumber, BindingSlice, RuleCut};
use ryo_programs::{BindEntry, BoundEmit, BoundRule, FilledRead, RuleReads};
use ryo_relations::{Catalog as _, CatalogService, Relation};
use ryo_store::{ColumnPoolService, Store};
use ryo_symbols::FrozenDictionary;
use ryo_table::{ColumnNumber, Count};
use ryo_tree::Presence;
use std::collections::BTreeMap;

#[test]
fn compute_file_demand_records_out_of_range_binding_as_unbound() {
    type TestStore = Store<ColumnPoolService<Off>, Off>;
    let frozen = FrozenScan::<()>::from_state(FrozenScanState {
        bindings: &[],
        languages: &[],
        paths: &[],
        hosted: &[],
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups: BTreeMap::new(),
        cut_bindings: FxHashSet::default(),
        open_counters: OpenCounters::default(),
    });
    let enabled = [EnabledRule {
        binding: BindingPlace(Count::from(4_usize)),
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    let demand = compute_file_demand::<TestStore, ()>(
        &frozen,
        &BTreeMap::new(),
        FileLanguage::Unclaimed,
        EnabledRules {
            selection: Selection::Individual,
            rules: &enabled,
        },
    );
    assert_eq!(demand.has_plan, Presence::Absent);
    assert_eq!(demand.initial_refusals.len(), 1_usize);
    assert!(matches!(
        demand.initial_refusals[0].refusal,
        FileRefusal::Unbound(_)
    ));
}

fn make_group(places: &[(BindingPlace, Option<Relation>)]) -> PreparedGroup {
    let mut place_to_binding = FxHashMap::default();
    let entries = places
        .iter()
        .enumerate()
        .map(|(idx, &(place, rel))| {
            let bnum = BindingNumber(Count::from(idx));
            let _old = place_to_binding.insert(place, bnum);
            let filled = rel.map_or_else(Vec::new, |relation| {
                vec![FilledRead {
                    relation,
                    demand: ryo_operators::Demand::Exists,
                }]
            });
            BindEntry {
                rule: RuleOrdinal::from(u32::try_from(idx).unwrap_or(0_u32)),
                binding: bnum,
                result: Ok(BoundRule {
                    emit: BoundEmit {
                        node: PlanNodeId::from(0_u32),
                        subject: ColumnNumber::from(0_u32),
                        key: Box::new([]),
                    },
                    cut: RuleCut::FileLocal,
                    reads: RuleReads {
                        filled: filled.into_boxed_slice(),
                        declared: Box::new([]),
                        tree: Box::new([]),
                        hosted: Box::new([]),
                    },
                    crossings: Box::new([]),
                }),
            }
        })
        .collect();
    PreparedGroup {
        bound: ryo_programs::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::service::step_nodes(BTreeMap::new()),
            Vec::new(),
            entries,
        ),
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        place_to_binding,
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        requirement_bindings: Count::from(places.len()),
        requirement_programs: Count::from(0_usize),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Regression test builds two groups and five outcomes covering affected, syntax-rejected, certified, unrelated, and other-group rules."
)]
#[test]
fn scoped_lazy_fill_failure_preserves_unrelated_syntax_rejected_and_certified_rules() {
    type TestStore = Store<ColumnPoolService<Off>, Off>;
    let rel = CatalogService.all()[0];
    let places = [0_usize, 1, 2].map(|i| BindingPlace(Count::from(i)));
    let bindings = [
        ScanBinding {
            load: Count::from(0_usize),
            rule: RuleOrdinal::from(0_u32),
            slice: BindingSlice::Ordinary,
            hosted: Box::new([]),
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        },
        ScanBinding {
            load: Count::from(1_usize),
            rule: RuleOrdinal::from(0_u32),
            slice: BindingSlice::Ordinary,
            hosted: Box::new([]),
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        },
        ScanBinding {
            load: Count::from(0_usize),
            rule: RuleOrdinal::from(1_u32),
            slice: BindingSlice::Ordinary,
            hosted: Box::new([]),
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        },
    ];
    let key0 = GroupKey {
        load: Count::from(0_usize),
        language: FileLanguage::Unclaimed,
    };
    let key1 = GroupKey {
        load: Count::from(1_usize),
        language: FileLanguage::Unclaimed,
    };
    let groups = BTreeMap::from([
        (
            key0,
            make_group(&[(places[0], Some(rel)), (places[2], None)]),
        ),
        (key1, make_group(&[(places[1], Some(rel))])),
    ]);
    let frozen = FrozenScan::<()>::from_state(FrozenScanState {
        bindings: &bindings,
        languages: &[],
        paths: &[],
        hosted: &[],
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups,
        cut_bindings: FxHashSet::default(),
        open_counters: OpenCounters::default(),
    });
    let mk_rule = |binding| EnabledRule {
        binding,
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    };
    let scoped = [
        mk_rule(places[0]),
        mk_rule(places[0]),
        mk_rule(places[0]),
        mk_rule(places[2]),
        mk_rule(places[1]),
    ];
    let mut findings = FileAnswers::<TestStore> {
        rules: [places[0], places[0], places[0], places[2], places[1]]
            .into_iter()
            .enumerate()
            .map(|(i, binding)| RuleOutcome {
                binding,
                answer: if i == 1 {
                    RuleAnswer::SyntaxRejected
                } else {
                    RuleAnswer::Empty {
                        partial: Vec::new(),
                    }
                },
            })
            .collect(),
    };
    let failed = FxHashMap::from_iter([(key0, vec![rel])]);
    let certified = FxHashSet::from_iter([Count::from(2_usize)]);
    apply_scoped_lazy_failures(
        &failed,
        FileLanguage::Unclaimed,
        &scoped,
        &certified,
        &frozen,
        &mut findings,
        Count::from(0_usize),
    );
    assert!(matches!(
        findings.rules[0].answer,
        RuleAnswer::Refused(FileRefusal::IncompleteFill)
    ));
    assert!(matches!(
        findings.rules[1].answer,
        RuleAnswer::SyntaxRejected
    ));
    assert!(
        findings.rules[2..]
            .iter()
            .all(|outcome| matches!(outcome.answer, RuleAnswer::Empty { .. }))
    );
}
