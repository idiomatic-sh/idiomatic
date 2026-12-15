//! The `reaching` service's cases: how many names of a parsed source some step binds or unbinds.
use super::interface::ListMutations as _;
use super::types::{FlowSource, ReachModel};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model_frames::service::ModelFramesService;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_reaching::service::ModelReachingService;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::model_view::types::ModelPart;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::model_view;
use crate::outbound::syntax::fixtures::model_view::ModelFixture;
use ryo_language::Count;

/// The source.
type Input = &'static str;
/// How many (namespace, name) pairs have a step that binds or unbinds them.
type Value = Count;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_name_bound_twice_and_deleted_is_one_mutated_name"),
        word: Word::Succeeds,
        input: || "x = 1\nx = 2\ndel x\nprint(x)\n",
        expect: Expect::Value(Count(1_usize)),
    },
    Case {
        name: CaseName(
            "a_name_of_the_module_the_same_name_in_a_function_and_the_function_itself_are_three",
        ),
        word: Word::Succeeds,
        input: || "x = 1\ndef f():\n    x = 2\n",
        expect: Expect::Value(Count(3_usize)),
    },
    Case {
        name: CaseName("a_source_that_only_reads_mutates_nothing"),
        word: Word::Succeeds,
        input: || "print(x)\n",
        expect: Expect::Value(Count(0_usize)),
    },
];

fn subject(source: Input) -> Value {
    let lookups = crate::factory::model_lookups(ModelLexicalService, QuietKit);
    let mut reach = ReachModel::default();
    model_view::viewed(
        &mut ModelFixture::new(&ryo_language::testing::trees::factory::new(QuietKit)),
        source,
        ryo_language::file_id_from_le_bytes((0_u32).to_le_bytes()),
        &mut |view| {
            let tree = view.tree;
            let model = view.semantics(ModelPart::Flow).model;
            ModelReachingService::new(
                ModelLexicalService,
                lookups.definitions.clone(),
                lookups.declarations.clone(),
                ModelFramesService::new(QuietKit),
                ModelNamesService,
                QuietKit,
            )
            .list_mutations(
                &mut reach,
                FlowSource {
                    names: &model.names,
                    lexical: &model.lexical,
                    definitions: &model.definitions,
                    schedule: &model.schedule,
                    tree,
                },
            );
        },
    );
    reach.mutation_count
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
