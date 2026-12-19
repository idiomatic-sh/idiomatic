//! Proof that `fills_are_complete` is flow-independent and every flow-dependent catalog
//! relation reports `FactAnswer::Partial` when `FlowState::Incomplete`.
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::model_flow::types::FlowState;
use crate::domain::model_view::types::PythonFile;
use crate::domain::model_view::types::{Analysed, Built, FillBuffers, PartState};
use crate::domain::node::types::{SyntaxFile, Wholeness};
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::inbound::use_cases::walk::fixtures::DirectFile;
use crate::outbound::syntax::fixtures::library as model_view;
use crate::outbound::syntax::fixtures::library::ModelFixture;
use ryo_language::CellWord;
use ryo_language::ColumnNumber;
use ryo_language::Demand;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::Relation;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as _;
use ryo_language::connection::concepts::facts::interface::WorkerFactsServicePort as _;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillCompleteness;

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
fn check_flow_incomplete_partial() -> String {
    let source = "def f(x):\n    y = x + 1\n    return y\n";
    let walk = crate::fixtures::contracts::indexed();
    let mut fixture = ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit));
    let mut buffers = FillBuffers::default();
    let mut issues = Vec::new();
    let mut ran = false;

    model_view::viewed(&mut fixture, source, FileId::from(0_u32), &mut |view| {
        ran = true;
        view.model.flow.state = FlowState::Incomplete;
        let target = view.model.target;
        let mut file = DirectFile {
            indexed: PythonFile {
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
            },
        };

        if walk.fills_are_complete(&file) != FillCompleteness::Complete {
            issues.push("fills_are_complete must be strictly flow-independent".to_owned());
        }
        let mut words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &FrozenDictionary::default(),
        );
        let policies = crate::fixtures::contracts::policies(QuietKit);
        let bound = crate::fixtures::contracts::bind(&policies, &walk);
        let mut fact_source = bound.open(&mut file);
        if fact_source.fills_are_complete() != FillCompleteness::Complete {
            issues.push(
                "FactSource::fills_are_complete must ignore FlowState::Incomplete".to_owned(),
            );
        }

        for rel in FLOW_RELATIONS {
            let mut sink = ColumnSink::default();
            let answer = crate::fixtures::contracts::fill(
                &mut fact_source,
                rel,
                &Demand::Exists,
                &mut words,
                &mut sink,
            );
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
            let answer = crate::fixtures::contracts::fill(
                &mut fact_source,
                rel,
                &demand,
                &mut words,
                &mut sink,
            );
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

#[derive(Clone, Copy, Debug)]
enum Given {
    /// `fills_are_complete` is flow-independent while flow-dependent fills report `Partial` under `FlowState::Incomplete`.
    FlowIncompletePartial,
}
type Input = Given;
type Value = String;
type Failure = WalkError;
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("fills_are_complete_is_flow_independent_and_incomplete_flow_reports_partial"),
    word: Word::Succeeds,
    input: || Given::FlowIncompletePartial,
    expect: Expect::Value(String::new()),
}];
fn subject(asked: Input) -> Value {
    match asked {
        Given::FlowIncompletePartial => check_flow_incomplete_partial(),
    }
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
