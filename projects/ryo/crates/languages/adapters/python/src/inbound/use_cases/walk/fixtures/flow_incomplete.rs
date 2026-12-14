//! Proof that `fills_are_complete_of` is flow-independent and every flow-dependent catalog
//! relation reports `FactAnswer::Partial` when `FlowState::Incomplete`.

use super::super::use_case::fills_are_complete_of;
use crate::domain::model_flow::types::FlowState;
use crate::domain::model_view::types::{Analysed, Built, FillBuffers, PartState};
use crate::domain::node::types::{SyntaxFile, Wholeness};
use crate::domain::relations::types::PythonFile;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::outbound::syntax::fixtures::model_view::{ModelFixture, viewed};
use ryo_language::{
    CellWord, ColumnNumber, Demand, FactAnswer, FactSource as _, FileId, FillCompleteness,
    FrozenDictionary, NameText, Relation, SyntaxCompleteness,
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
    let walk = crate::fixtures::contracts::walk_with_nodes(crate::domain::node::factory::new());
    let mut fixture = ModelFixture::new(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut buffers = FillBuffers::default();
    let mut issues = Vec::new();
    let mut ran = false;

    viewed(&mut fixture, source, FileId::from(0_u32), &mut |view| {
        ran = true;
        view.model.flow.state = FlowState::Incomplete;
        let target = view.model.target;
        let mut file = PythonFile {
            builder: &walk.ports.builder,
            indentation: &walk.ports.indentation,
            evaluations: &walk.ports.evaluations,
            terminals: &walk.ports.terminals,
            shapes: &walk.ports.shapes,
            keys: &walk.ports.keys,
            renderer: &walk.ports.renderer,
            types: &walk.ports.types,
            layout: &walk.ports.layout,
            syntax: SyntaxFile {
                table: view.table,
                nodes: view.tree.nodes,
                tree: view.tree,
                text: NameText::from(source),
                file: view.file,
                completeness: Wholeness {
                    syntax: SyntaxCompleteness::Complete,
                    lexical: SyntaxCompleteness::Complete,
                },
            },
            target,
            model: view.model,
            built: Built {
                lexical: PartState::Ready,
                resolution: PartState::Ready,
                flow: PartState::Ready,
                reads_by_name: PartState::Ready,
                shadows_by_binding: PartState::Ready,
                reads_by_node: PartState::Ready,
            },
            analysed: Analysed::default(),
            buffers: &mut buffers,
        };

        if fills_are_complete_of(file.syntax.completeness, file.target)
            != FillCompleteness::Complete
        {
            issues.push("fills_are_complete_of must be strictly flow-independent".to_owned());
        }
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(QuietKit),
            &FrozenDictionary::default(),
        );
        let reader = crate::factory::direct_walk(
            QuietKit,
            crate::domain::node::service::NodeService,
            crate::factory::lexical_facts(crate::domain::node::service::NodeService, QuietKit),
        );
        let mut fact_source = ryo_language::connection::factory::new(&reader, &mut file);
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
        issues.push("viewed callback did not execute".to_owned());
    }
    issues.join("\n")
}
