//! The `definitions` service's cases: the definitions a parsed source makes of a name in its module, in source order.

use super::interface::ModelDefinitionsServicePort;
use super::types::DefinitionWord;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_lexical::interface::ModelLexical as _;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_names::interface::FindName as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::fixtures::contract::QuietKit;

use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::model_view::types::ModelPart;
use crate::outbound::syntax::fixtures::model_view::{ModelFixture, viewed};
use ryo_language::{FileId, NameText};

/// The source and the name asked about.
type Input = (&'static str, &'static str);
/// What each definition of the name in the module is, in source order.
type Value = &'static [DefinitionWord];
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_function_local_name_has_no_module_definitions_between_module_bindings"),
        word: Word::Succeeds,
        input: || {
            (
                "before = 1\ndef f():\n    local = 2\n    return local\nafter = 3\n",
                "local",
            )
        },
        expect: Expect::Value(&[]),
    },
    Case {
        name: CaseName(
            "an_import_of_a_dotted_name_a_function_and_an_assignment_define_the_same_name",
        ),
        word: Word::Succeeds,
        input: || ("import a.b\nasync def a(): pass\na = 1\n", "a"),
        expect: Expect::Value(&[
            DefinitionWord::Import,
            DefinitionWord::AsyncFunction,
            DefinitionWord::Variable,
        ]),
    },
    Case {
        name: CaseName("a_global_assignment_in_a_function_defines_the_modules_name"),
        word: Word::Succeeds,
        input: || ("def f():\n    global total\n    total = 1\n", "total"),
        expect: Expect::Value(&[DefinitionWord::Variable]),
    },
    Case {
        name: CaseName("a_parameter_is_not_a_definition_of_the_module"),
        word: Word::Succeeds,
        input: || ("def f(first, /, *rest):\n    return first\n", "first"),
        expect: Expect::Value(&[]),
    },
];

fn subject((source, name): Input) -> Value {
    let lookups = crate::factory::model_lookups(ModelLexicalService, QuietKit);
    let mut words = Vec::new();
    viewed(
        &mut ModelFixture::new(&ryo_language::testing::trees::factory::new(QuietKit)),
        source,
        FileId::from(0),
        &mut |view| {
            let model = view.semantics(ModelPart::Lexical).model;
            let Some(code) = ModelNamesService.find(&model.names, NameText::from(name)) else {
                return;
            };
            for definition in lookups
                .definitions
                .definitions_of(&model.definitions, MODULE, code)
            {
                words.extend(
                    model
                        .definitions
                        .all
                        .get(usize::from(*definition))
                        .map(|found| found.word),
                );
            }
        },
    );
    Box::leak(words.into_boxed_slice())
}

/// Exercise the production port against a parsed module with known bindings.
fn check(service: &impl ModelDefinitionsServicePort) {
    use crate::outbound::syntax::fixtures::model_view::{IndexedModel, module};
    let mut fixture = ModelFixture::new(&ryo_language::testing::trees::factory::new(QuietKit));
    let parsed = module(crate::fixtures::contracts::REBIND, fixture.settings);
    let indexed = IndexedModel::new(&mut fixture, &parsed);
    let mut file = indexed.view(&mut fixture, FileId::from(0));
    let read = file.semantics(ModelPart::Lexical);
    let model = read.model;
    let at = ryo_language::Position::from(5);
    let name = ModelLexicalService.name_of(&model.lexical, at);
    let word = DefinitionWord::Variable;
    let expected = super::types::NameDefinition {
        at,
        name,
        owner: MODULE,
        kind: ryo_language::DeclarationKind::Variable,
        word,
        named: ryo_language::ByteSpan {
            start: ryo_language::Offset::from(6),
            end: ryo_language::Offset::from(7),
        },
    };
    let codes = [
        super::types::DefinitionCode(0),
        super::types::DefinitionCode(1),
    ];
    assert_eq!(
        service.definition_of(&model.definitions, at),
        Some(&expected)
    );
    assert_eq!(
        service.definitions_of(&model.definitions, MODULE, name),
        codes
    );
    assert_eq!(
        service.place_of(&model.definitions, super::types::DefinitionCode(1)),
        at
    );
    let mut lexical = model.lexical.clone();
    assert_eq!(
        service.routed(&mut lexical, &model.definitions, read.tree),
        super::types::Routing::Kept
    );
}

#[test]
fn succeeds() {
    let declarations =
        crate::domain::model_declarations::factory::new(ModelLexicalService, QuietKit);
    check(&super::factory::new(
        ModelLexicalService,
        declarations,
        QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    run(REDIRECTS, Word::Succeeds, |source| {
        Ok(routed_deletion(source))
    });
}

/// A deletion skips the function between the declaration and the binding.
const REDIRECTS: &[Case<&'static str, Option<u32>, Failure>] = &[Case {
    name: CaseName("routed_deletion_follows_nonlocal_binding"),
    word: Word::Succeeds,
    input: || "def outer():\n    x = 1\n    def middle():\n        def inner():\n            nonlocal x\n            del x\n",
    expect: Expect::Value(Some(1)),
}];

/// Observe the routing pass and its nested lookup with separate selected recorders.
fn routed_deletion(source: &str) -> Option<u32> {
    use crate::domain::model_declarations::interface::BuildDeclarations as _;
    use crate::domain::model_definitions::interface::BuildDefinitions as _;
    use crate::domain::model_lexical::interface::BuildLexical as _;
    use crate::domain::model_view::types::SemanticModel;
    use crate::outbound::syntax::fixtures::model_view::{IndexedModel, module};
    use ryo_language::Position;
    const ROUTE: &str =
        "ryo_python::domain::model_definitions::service::ModelDefinitionsService.routed";
    const BIND: &str =
        "ryo_python::domain::model_declarations::service::ModelDeclarationsService.binding_scope";
    let mut fixture = ModelFixture::new(&ryo_language::testing::trees::factory::new(QuietKit));
    let parsed = module(source, fixture.settings);
    let indexed = IndexedModel::new(&mut fixture, &parsed);
    let file = indexed.view(&mut fixture, FileId::from(0));
    let tree = file.tree;
    let mut model = SemanticModel::default();
    let builder = crate::domain::model_view::factory::new(&crate::factory::model_lookups(
        ModelLexicalService,
        QuietKit,
    ));
    builder
        .lexical
        .build(&mut model.lexical, &mut model.names, tree);
    builder.declarations.build(&mut model.lexical, tree);
    builder
        .definitions
        .build(&mut model.definitions, &model.lexical, &model.names, tree);
    let outer = Position::from(1);
    let [initial] = model.lexical.hazards.as_slice() else {
        panic!("one deletion");
    };
    assert_ne!(initial.scope, outer);
    let route = ryo_replay::PointProbe::new(ROUTE);
    let bind = ryo_replay::PointProbe::new(BIND);
    let declarations = crate::domain::model_declarations::factory::new(
        ModelLexicalService,
        bind.worker().at_point(BIND),
    );
    let service = super::factory::new(
        ModelLexicalService,
        declarations,
        route.worker().at_point(ROUTE),
    );
    let result = route
        .verify_once(|| {
            bind.verify_once(|| service.routed(&mut model.lexical, &model.definitions, tree))
        })
        .expect("one routing pass")
        .expect("one nested binding lookup");
    assert_eq!(result, super::types::Routing::Moved);
    model
        .lexical
        .hazards
        .first()
        .map(|hazard| u32::from(hazard.scope))
}
