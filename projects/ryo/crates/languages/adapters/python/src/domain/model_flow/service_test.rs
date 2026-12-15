//! The `flow` service's cases: the state of each read of a parsed source, in evaluation order.
use super::interface::BuildFlow as _;
use super::service::ModelFlowService;
use super::types::FlowModel;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model_frames::interface::FrameLookup;
use crate::domain::model_frames::service::ModelFramesService;
use crate::domain::model_frames::types::{FrameCode, FrameModel, Reaching};
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_lexical::types::NamespaceKey;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_reaching::service::ModelReachingService;
use crate::domain::model_reaching::types::{FlowReadState, FlowSource};
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::model_view::types::ModelPart;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::model_view;
use crate::outbound::syntax::fixtures::model_view::ModelFixture;
use ryo_language::{FileId, Position};

/// The source.
type Input = (&'static str, Visibility);

/// Which namespace bindings the reaching pass can see.
#[derive(Clone, Copy, Debug)]
enum Visibility {
    /// The actual environment produced by the frame interpreter.
    Linked,
    /// A replacement environment in which no name is bound.
    Empty,
}
/// What can reach each read, in evaluation order.
type Value = &'static [FlowReadState];
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("both_arms_of_a_condition_reach_the_read_after_it"),
        word: Word::Succeeds,
        input: || {
            (
                "if c:\n    x = 1\nelse:\n    x = 2\nx\n",
                Visibility::Linked,
            )
        },
        expect: Expect::Value(&[FlowReadState::Unbound, FlowReadState::Alternatives]),
    },
    Case {
        name: CaseName("a_name_bound_in_one_arm_only_is_possibly_unbound"),
        word: Word::Succeeds,
        input: || ("if c:\n    x = 1\nx\n", Visibility::Linked),
        expect: Expect::Value(&[FlowReadState::Unbound, FlowReadState::PossiblyUnbound]),
    },
    Case {
        name: CaseName("a_read_in_a_loop_before_a_later_binding_of_the_loop_is_uncertain"),
        word: Word::Succeeds,
        input: || ("x = 0\nwhile c:\n    x\n    x = 1\n", Visibility::Linked),
        expect: Expect::Value(&[FlowReadState::Unbound, FlowReadState::Uncertain]),
    },
    Case {
        name: CaseName("a_first_read_can_see_a_later_binding_on_the_next_iteration"),
        word: Word::Succeeds,
        input: || {
            (
                "while True:\n    value\n    value = 1\n",
                Visibility::Linked,
            )
        },
        expect: Expect::Value(&[FlowReadState::Uncertain]),
    },
    Case {
        name: CaseName("a_later_binding_of_another_name_does_not_reach_the_read"),
        word: Word::Succeeds,
        input: || {
            (
                "while True:\n    value\n    other = 1\n",
                Visibility::Linked,
            )
        },
        expect: Expect::Value(&[FlowReadState::Unbound]),
    },
    Case {
        name: CaseName("joining_a_conditional_deletion_keeps_the_binding_and_its_possible_absence"),
        word: Word::Succeeds,
        input: || ("x = 1\nif c:\n    del x\nx\n", Visibility::Linked),
        expect: Expect::Value(&[
            FlowReadState::Unbound,
            FlowReadState::Unique,
            FlowReadState::PossiblyUnbound,
        ]),
    },
    Case {
        name: CaseName("a_deleted_name_is_unbound"),
        word: Word::Succeeds,
        input: || ("x = 1\ndel x\nx\n", Visibility::Linked),
        expect: Expect::Value(&[FlowReadState::Unique, FlowReadState::Unbound]),
    },
    Case {
        name: CaseName("a_name_a_function_deletes_is_its_own_and_is_not_looked_up_around_it"),
        word: Word::Succeeds,
        input: || ("def handlers(v):\n    del handlers\n", Visibility::Linked),
        expect: Expect::Value(&[FlowReadState::Unbound]),
    },
    Case {
        name: CaseName("the_linked_frame_exposes_the_assignment_to_the_read"),
        word: Word::Succeeds,
        input: || ("x = 1\nx\n", Visibility::Linked),
        expect: Expect::Value(&[FlowReadState::Unique]),
    },
    Case {
        name: CaseName("reaching_uses_the_selected_frame_lookup"),
        word: Word::Succeeds,
        input: || ("x = 1\nx\n", Visibility::Empty),
        expect: Expect::Value(&[FlowReadState::Unbound]),
    },
];

/// A lookup double without any visible bindings.
struct EmptyFrames;

impl FrameLookup for EmptyFrames {
    fn lookup(
        &self,
        _model: &FrameModel,
        _frame: FrameCode,
        _key: NamespaceKey,
    ) -> Option<Reaching> {
        None
    }
    fn wildcard_frame(
        &self,
        _model: &FrameModel,
        _frame: FrameCode,
        _scope: Position,
    ) -> Option<FrameCode> {
        None
    }
}

fn subject((source, visibility): Input) -> Value {
    let lookups = crate::factory::model_lookups(ModelLexicalService, QuietKit);
    let mut flow = FlowModel::default();
    model_view::viewed(
        &mut ModelFixture::new(&ryo_language::testing::trees::factory::new(QuietKit)),
        source,
        FileId::from(0),
        &mut |view| {
            let tree = view.tree;
            let model = view.semantics(ModelPart::Flow).model;
            let input = FlowSource {
                names: &model.names,
                lexical: &model.lexical,
                definitions: &model.definitions,
                schedule: &model.schedule,
                tree,
            };
            match visibility {
                Visibility::Linked => crate::domain::model_view::factory::new(&lookups)
                    .flow
                    .build(&mut flow, input),
                Visibility::Empty => {
                    let lexical = ModelLexicalService;
                    let definitions = lookups.definitions.clone();
                    let declarations = lookups.declarations.clone();
                    let frames = ModelFramesService::new(QuietKit);
                    let reaching = ModelReachingService::new(
                        lexical,
                        definitions.clone(),
                        declarations.clone(),
                        EmptyFrames,
                        ModelNamesService,
                        QuietKit,
                    );
                    ModelFlowService::new(
                        lexical,
                        definitions,
                        declarations,
                        frames,
                        reaching,
                        QuietKit,
                    )
                    .build(&mut flow, input);
                }
            }
        },
    );
    Box::leak(flow.reads.iter().map(|read| read.state).collect())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
