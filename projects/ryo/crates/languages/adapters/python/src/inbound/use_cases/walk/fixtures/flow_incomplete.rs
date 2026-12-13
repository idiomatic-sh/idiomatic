//! Proof that `fills_are_complete_of` is flow-independent and every flow-dependent catalog
//! relation reports `FactAnswer::Partial` when `FlowState::Incomplete`.

use super::super::service::fills_are_complete_of;
use crate::domain::model_flow::types::FlowState;
use crate::domain::model_view::types::PartState;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::walking::{declared_keys, whole_demand, with_parsed};
use ryo_language::{
    CellWord, ColumnNumber, Demand, FactAnswer, FactSource as _, FileSources as _,
    FillCompleteness, FillExtent, FrozenDictionary, Missing, PartialRows, Relation, WalkFiles,
};

/// Relations requiring flow analysis.
const FLOW_RELATIONS: [Relation; 6] = [
    Relation::BindingEvent,
    Relation::BindingRead,
    Relation::BindingResolution,
    Relation::BindingShadow,
    Relation::BindingUse,
    Relation::LookupScope,
];

/// Verifies `fills_are_complete` ignores `FlowState::Incomplete` while flow-dependent fills report `Partial`.
pub(in super::super) fn check_flow_incomplete_partial() -> String {
    // Rebind y so BindingShadow also has a real row and a matching key.
    let source = "def f(x):\n    y = x + 1\n    y = y + 1\n    return y\n";
    let walk = crate::fixtures::contracts::walk();
    let mut issues = Vec::new();
    let mut ran = false;

    with_parsed(&walk, source, |file| {
        ran = true;
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(QuietKit),
            &FrozenDictionary::default(),
        );
        let sources = WalkFiles::new(&walk, &QuietKit);
        // Let production fills build flow and all three indexes. Keep the same file,
        // dictionary and matching keys when the analysis subsequently becomes partial.
        let mut keys = Vec::new();
        {
            let mut facts = sources.file_source(file);
            for rel in FLOW_RELATIONS {
                let mut whole = ColumnSink::default();
                let answer = facts.fill(rel, &whole_demand(rel), &mut words, &mut whole);
                assert!(
                    matches!(answer, FactAnswer::Answered(_)),
                    "{rel:?}: {answer:?}"
                );
                assert!(
                    whole.columns.first().is_some_and(|rows| !rows.is_empty()),
                    "no complete rows for {rel:?}"
                );
                for (_, place, _) in declared_keys(rel) {
                    let Some(&key) = whole.columns.get(place).and_then(|column| column.first())
                    else {
                        panic!("missing {rel:?} key column {place}");
                    };
                    let column = ColumnNumber::from(u32::try_from(place).unwrap_or(u32::MAX));
                    let mut keyed = ColumnSink::default();
                    let keyed_answer =
                        facts.fill(rel, &Demand::Key { column, key }, &mut words, &mut keyed);
                    assert_eq!(
                        keyed_answer,
                        FactAnswer::Answered(FillExtent::Asked),
                        "{rel:?}"
                    );
                    assert!(
                        keyed.columns.first().is_some_and(|rows| !rows.is_empty()),
                        "no complete rows for {rel:?} key {key:?}"
                    );
                    keys.push((rel, column, key));
                }
            }
        }
        assert_eq!(keys.len(), 3);
        assert_eq!(file.built.flow, PartState::Ready);
        assert_eq!(file.model.flow.state, FlowState::Complete);
        assert_ne!(file.model.flow.reads_by_name.len(), 0_usize);
        assert_ne!(file.model.flow.shadows_by_binding.len(), 0_usize);
        assert_ne!(file.model.flow.reads_by_node.len(), 0_usize);
        file.model.flow.state = FlowState::Incomplete;

        if fills_are_complete_of(file.ast.completeness, file.target) != FillCompleteness::Complete {
            issues.push("fills_are_complete_of must be strictly flow-independent".to_owned());
        }
        let mut fact_source = sources.file_source(file);
        if fact_source.fills_are_complete() != FillCompleteness::Complete {
            issues.push(
                "FactSource::fills_are_complete must ignore FlowState::Incomplete".to_owned(),
            );
        }

        let expected = FactAnswer::Partial(PartialRows {
            cause: "binding analysis requires complete supported syntax"
                .to_owned()
                .into(),
            missing: Missing::Any,
        });
        let mut check = |rel, demand| {
            let mut sink = ColumnSink::default();
            let answer = fact_source.fill(rel, &demand, &mut words, &mut sink);
            if answer != expected || sink.columns.iter().any(|column| !column.is_empty()) {
                issues.push(format!(
                    "{rel:?} {demand:?} returned {answer:?}, expected incomplete flow with no rows"
                ));
            }
        };
        for rel in FLOW_RELATIONS {
            check(rel, Demand::Exists);
            check(rel, whole_demand(rel));
        }
        for (rel, column, key) in keys {
            check(rel, Demand::Key { column, key });
            check(
                rel,
                Demand::Key {
                    column,
                    key: CellWord::from(0_u64),
                },
            );
        }
    });
    if !ran {
        issues.push("parsed callback did not execute".to_owned());
    }
    issues.join("\n")
}
