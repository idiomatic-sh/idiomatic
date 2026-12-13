//! Proof that `fills_are_complete_of` is flow-independent and every flow-dependent catalog
//! relation reports `FactAnswer::Partial` when `FlowState::Incomplete`.

use super::super::service::fills_are_complete_of;
use crate::domain::model_flow::types::FlowState;
use crate::domain::model_view::types::{Built, PartState};
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::walking::with_parsed;
use ryo_language::{
    CellWord, ColumnNumber, Demand, FactAnswer, FactSource as _, FileSources as _,
    FillCompleteness, FrozenDictionary, Relation, WalkFiles,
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
    let source = "def f(x):\n    y = x + 1\n    return y\n";
    let walk = crate::fixtures::contracts::walk();
    let mut issues = Vec::new();
    let mut ran = false;

    with_parsed(&walk, source, |file| {
        ran = true;
        file.model.flow.state = FlowState::Incomplete;
        file.built = Built {
            lexical: PartState::Ready,
            resolution: PartState::Ready,
            flow: PartState::Ready,
            reads_by_name: PartState::Ready,
            shadows_by_binding: PartState::Ready,
            reads_by_node: PartState::Ready,
        };

        if fills_are_complete_of(file.ast.completeness, file.target) != FillCompleteness::Complete {
            issues.push("fills_are_complete_of must be strictly flow-independent".to_owned());
        }
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(QuietKit),
            &FrozenDictionary::default(),
        );
        let sources = WalkFiles::new(&walk, &QuietKit);
        let mut fact_source = sources.file_source(file);
        if fact_source.fills_are_complete() != FillCompleteness::Complete {
            issues.push(
                "FactSource::fills_are_complete must ignore FlowState::Incomplete".to_owned(),
            );
        }

        for rel in FLOW_RELATIONS {
            let mut sink = ColumnSink::default();
            let answer = fact_source.fill(rel, &Demand::Exists, &mut words, &mut sink);
            if !matches!(answer, FactAnswer::Partial(_)) {
                issues.push(format!(
                    "{rel:?} whole fill returned {answer:?}, expected Partial"
                ));
            }
        }
        let keyed_flow_relations = [
            (Relation::BindingRead, ColumnNumber::from(1_u32)),
            (Relation::BindingShadow, ColumnNumber::from(0_u32)),
            (Relation::LookupScope, ColumnNumber::from(0_u32)),
        ];
        for (rel, col) in keyed_flow_relations {
            let mut sink = ColumnSink::default();
            let demand = Demand::Key {
                column: col,
                key: CellWord::from(0_u64),
            };
            let answer = fact_source.fill(rel, &demand, &mut words, &mut sink);
            if !matches!(answer, FactAnswer::Partial(_)) {
                issues.push(format!(
                    "{rel:?} keyed fill returned {answer:?}, expected Partial"
                ));
            }
        }
    });
    if !ran {
        issues.push("parsed callback did not execute".to_owned());
    }
    issues.join("\n")
}
