//! Proof that `fills_are_complete_of` is flow-independent and every flow-dependent catalog
//! relation reports `FactAnswer::Partial` when `FlowState::Incomplete`.

use super::super::service::fills_are_complete_of;
use crate::domain::binding_facts::interface::BindingFacts as _;
use crate::domain::lexical_facts::interface::LexicalFacts as _;
use crate::domain::model_flow::types::FlowState;
use crate::domain::model_view::types::{Analysed, Built, FillBuffers, PartState, PythonWalk};
use crate::domain::node::types::{SyntaxFile, Wholeness};
use crate::domain::relations::types::PythonFile;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::outbound::syntax::fixtures::model_view::{ModelFixture, viewed};
use ryo_language::{
    CellWord, ColumnNumber, Connection as _, ConnectionService, Demand, FactAnswer,
    FactSource as _, FileId, FillCompleteness, FrozenDictionary, NameText, Relation,
    SyntaxCompleteness, layer,
};

/// Verifies `fills_are_complete` ignores `FlowState::Incomplete` while flow-dependent fills report `Partial`.
pub(in super::super) fn check_flow_incomplete_partial() -> String {
    let source = "def f(x):\n    y = x + 1\n    return y\n";
    let mut fixture = ModelFixture::default();
    let mut buffers = FillBuffers::default();
    let mut issues = Vec::new();
    let mut ran = false;

    viewed(&mut fixture, source, FileId::from(0_u32), &mut |view| {
        ran = true;
        view.model.flow.state = FlowState::Incomplete;
        let target = view.model.target;
        let mut file = PythonFile {
            bindings: &crate::domain::binding_facts::service::BindingFactsService.writer(QuietKit),
            lexical: &crate::domain::lexical_facts::service::LexicalFactsService.writer(QuietKit),
            builder: &crate::model_builder(QuietKit),
            evaluations:
                &crate::domain::annotation_evaluation::service::AnnotationEvaluationService::new(
                    QuietKit,
                ),
            terminals: &crate::domain::terminal_facts::service::TerminalFactsService::new(QuietKit),
            layout: &crate::domain::layout_facts::service::LayoutFactsService::new(QuietKit),
            indentation: &crate::domain::indent_region::service::IndentRegionService::new(
                crate::domain::layout_facts::service::LayoutFactsService::new(QuietKit),
                QuietKit,
            ),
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
        let mut words = layer(&FrozenDictionary::default());
        let mut fact_source =
            ConnectionService.file_source::<PythonWalk<QuietKit>, _>(&mut file, &QuietKit);
        if fact_source.fills_are_complete() != FillCompleteness::Complete {
            issues.push(
                "FactSource::fills_are_complete must ignore FlowState::Incomplete".to_owned(),
            );
        }

        let flow_relations = [
            Relation::BindingEvent,
            Relation::BindingRead,
            Relation::BindingResolution,
            Relation::BindingShadow,
            Relation::BindingUse,
            Relation::LookupScope,
        ];
        for rel in flow_relations {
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
