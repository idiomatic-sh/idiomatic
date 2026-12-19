//! The `reaching` service's cases: how many names of a parsed source some step binds or unbinds.
use super::interface::ListMutationsServicePort;
use super::types::{FlowSource, ReachModel};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_language::FileId;

use crate::domain::model_view::types::ModelPart;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::library as model_view;
use crate::outbound::syntax::fixtures::library::ModelFixture;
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

fn subject(service: &impl ListMutationsServicePort, source: Input) -> Value {
    let mut reach = ReachModel::default();
    model_view::viewed(
        &mut ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit)),
        source,
        FileId::from(0_u32),
        &mut |view| {
            let tree = view.tree;
            let model = view.semantics(ModelPart::Flow).model;
            service.list_mutations(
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

fn check(service: &impl ListMutationsServicePort) {
    assert_eq!(subject(service, "x = y\ny = x\n"), Count(2_usize));
}
#[test]
fn succeeds() {
    let service = {
        let lookups = crate::fixtures::contracts::model_lookups(
            crate::fixtures::contracts::scopes(),
            QuietKit,
        );
        crate::domain::model_reaching::factory::new(
            crate::fixtures::contracts::scopes(),
            lookups.definitions.clone(),
            lookups.declarations.clone(),
            crate::domain::model_frames::factory::new(QuietKit),
            crate::fixtures::contracts::spelling(),
            QuietKit,
        )
    };
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}
