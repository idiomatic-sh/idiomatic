//! The `resolution` service's cases: the one definition the static rule gives the last name a parsed source reads.
use super::interface::ModelResolutionServicePort;
use super::types::ResolvedBinding;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort as _;
use crate::domain::model_lexical::interface::ModelLexicalServicePort as _;
use crate::domain::model_lexical::types::{NameUse, NodeClass};

use crate::domain::model_view::types::ModelPart;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::library as model_view;
use crate::outbound::syntax::fixtures::library::{IndexedModel, ModelFixture};
use ryo_language::FileId;
use ryo_language::Position;

/// The source.
type Input = &'static str;
/// Where the name of the definition the last read resolves to starts; none when it resolves to no definition.
type Value = Option<u32>;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("of_two_alternative_imports_the_later_one_in_source_order_answers"),
        word: Word::Succeeds,
        input: || "if c:\n    import a as m\nelse:\n    import b as m\nm\n",
        expect: Expect::Value(Some(46_u32)),
    },
    Case {
        name: CaseName(
            "a_function_body_reads_the_last_module_definition_whatever_comes_after_the_function",
        ),
        word: Word::Succeeds,
        input: || "x = 1\ndef f():\n    return x\nx = 2\nf\ndef g():\n    return x\n",
        expect: Expect::Value(Some(28_u32)),
    },
    Case {
        name: CaseName("the_value_of_an_assignment_does_not_read_its_own_target"),
        word: Word::Succeeds,
        input: || "x = 1\nx = x\n",
        expect: Expect::Value(Some(0_u32)),
    },
    Case {
        name: CaseName("a_name_the_file_never_defines_resolves_to_nothing"),
        word: Word::Succeeds,
        input: || "print\n",
        expect: Expect::Value(None),
    },
];

fn subject(source: Input) -> Value {
    let lookups =
        crate::fixtures::contracts::model_lookups(crate::fixtures::contracts::scopes(), QuietKit);
    let mut answer = None;
    model_view::viewed(
        &mut ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit)),
        source,
        FileId::from(0_u32),
        &mut |view| {
            let model = view.semantics(ModelPart::Resolution).model;
            let last = (0..model.lexical.class.len()).rev().find(|number| {
                model.lexical.class.get(*number) == Some(&NodeClass::Name)
                    && model.lexical.usage.get(*number) == Some(&NameUse::Load)
            });
            answer = last
                .and_then(|number| {
                    Option::from(lookups.resolution.resolved_at(
                        &model.resolution,
                        Position::from(u32::try_from(number).unwrap_or(u32::MAX)),
                    ))
                })
                .and_then(|found| {
                    Option::<&_>::from(lookups.definitions.definition_of(&model.definitions, found))
                })
                .map(|definition| u32::from(definition.named.start));
        },
    );
    answer
}

/// Exercise the production port against a parsed module with known bindings.
fn check(service: &impl ModelResolutionServicePort) {
    let mut fixture = ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit));
    let parsed = model_view::module(crate::fixtures::contracts::REBIND, fixture.settings);
    let indexed = IndexedModel::new(&mut fixture, &parsed);
    let mut file = indexed.view(&mut fixture, FileId::from(0));
    let read = file.semantics(ModelPart::Resolution);
    let model = read.model;
    let at = Position::from(8);
    let name = crate::fixtures::contracts::scopes().name_of(&model.lexical, at);
    let binding = ResolvedBinding::Bound(Position::from(5));
    assert_eq!(service.resolved_at(&model.resolution, at), binding);
    assert_eq!(
        service.resolve(&model.definitions, &model.lexical, read.tree, at, name),
        binding
    );
    assert_eq!(
        service.proof_of(
            &model.definitions,
            &model.lexical,
            &model.names,
            at,
            name,
            binding
        ),
        super::types::OriginProof::Proven
    );
}

#[test]
fn succeeds() {
    let declarations = crate::domain::model_declarations::factory::new(
        crate::fixtures::contracts::scopes(),
        QuietKit,
    );
    let definitions = crate::domain::model_definitions::factory::new(
        crate::fixtures::contracts::scopes(),
        declarations.clone(),
        crate::fixtures::contracts::spelling(),
        QuietKit,
    );
    check(&super::factory::new(
        crate::fixtures::contracts::scopes(),
        declarations,
        definitions,
        crate::fixtures::contracts::spelling(),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
