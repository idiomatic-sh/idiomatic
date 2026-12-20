//! The `declarations` service's cases: where the innermost function of a parsed source binds a name.
use super::interface::ModelDeclarationsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model_lexical::interface::ModelLexicalServicePort as _;
use crate::domain::model_lexical::types::{NodeClass, RedirectTarget, ScopeRedirect};
use crate::domain::model_names::interface::FindNameServicePort as _;
use crate::domain::model_names::types::FoundName;

use crate::domain::model_view::types::ModelPart;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::library as model_view;
use crate::outbound::syntax::fixtures::library::{IndexedModel, ModelFixture};
use ryo_language::FileId;
use ryo_language::NameText;
use ryo_language::Position;

/// The source and the name asked about in its last function.
type Input = (&'static str, &'static str);
/// Where that function binds the name instead of in itself, when it says.
type Value = Option<ScopeRedirect>;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_global_name_is_bound_in_the_module"),
        word: Word::Succeeds,
        input: || ("def f():\n    global x\n    x = 1\n", "x"),
        expect: Expect::Value(Some(ScopeRedirect::Global)),
    },
    Case {
        name: CaseName("a_nonlocal_name_is_bound_in_the_enclosing_function"),
        word: Word::Succeeds,
        input: || {
            (
                "def f():\n    x = 0\n    def g():\n        nonlocal x\n        x = 1\n",
                "x",
            )
        },
        expect: Expect::Value(Some(ScopeRedirect::Nonlocal)),
    },
    Case {
        name: CaseName("the_first_declaration_of_a_name_holds"),
        word: Word::Succeeds,
        input: || {
            (
                "def f():\n    def g():\n        nonlocal x\n        global x\n",
                "x",
            )
        },
        expect: Expect::Value(Some(ScopeRedirect::Nonlocal)),
    },
    Case {
        name: CaseName("an_undeclared_name_is_bound_where_it_is"),
        word: Word::Succeeds,
        input: || ("def f():\n    global x\n    y = 1\n", "y"),
        expect: Expect::Value(None),
    },
];

fn subject((source, name): Input) -> Value {
    let lookups =
        crate::fixtures::contracts::model_lookups(crate::fixtures::contracts::scopes(), QuietKit);
    let mut answer = None;
    model_view::viewed(
        &mut ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit)),
        source,
        FileId::from(0),
        &mut |view| {
            let model = view.semantics(ModelPart::Lexical).model;
            let function = model
                .lexical
                .class
                .iter()
                .rposition(|class| *class == NodeClass::FunctionDef);
            let code =
                crate::fixtures::contracts::spelling().find(&model.names, NameText::from(name));
            if let (Some(function), FoundName::Code(code)) = (function, code) {
                answer = Option::from(lookups.declarations.redirect_of(
                    &model.lexical,
                    Position::from(u32::try_from(function).unwrap_or(u32::MAX)),
                    code,
                ));
            }
        },
    );
    answer
}

/// The first line of the scope the last function of the source binds the name in.
type Where = &'static str;

/// The rows of the namespace a `nonlocal` name is bound in.
const NAMESPACES: &[Case<Input, Where, Failure>] = &[
    Case {
        name: CaseName("a_nonlocal_name_is_bound_in_the_function_around_that_binds_it"),
        word: Word::Succeeds,
        input: || {
            (
                "def f():\n    x = 0\n    def g():\n        nonlocal x\n        x = 1\n",
                "x",
            )
        },
        expect: Expect::Value("def f():"),
    },
    Case {
        name: CaseName("a_nonlocal_name_skips_a_function_around_that_does_not_bind_it"),
        word: Word::Succeeds,
        input: || {
            (
                "def test():\n    name = 1\n    def decorator():\n        def inner():\n            nonlocal name\n            name = 2\n",
                "name",
            )
        },
        expect: Expect::Value("def test():"),
    },
    Case {
        name: CaseName("a_nonlocal_name_passes_through_a_function_that_declares_it_nonlocal_too"),
        word: Word::Succeeds,
        input: || {
            (
                "def f():\n    x = 0\n    def g():\n        nonlocal x\n        def h():\n            nonlocal x\n            x = 1\n",
                "x",
            )
        },
        expect: Expect::Value("def f():"),
    },
];

fn bound_in((source, name): Input) -> Where {
    let lookups =
        crate::fixtures::contracts::model_lookups(crate::fixtures::contracts::scopes(), QuietKit);
    let mut answer = "";
    model_view::viewed(
        &mut ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit)),
        source,
        FileId::from(0),
        &mut |view| {
            let tree = view.tree;
            let model = view.semantics(ModelPart::Lexical).model;
            let function = model
                .lexical
                .class
                .iter()
                .rposition(|class| *class == NodeClass::FunctionDef);
            let code =
                crate::fixtures::contracts::spelling().find(&model.names, NameText::from(name));
            if let (Some(function), FoundName::Code(code)) = (function, code) {
                let scope = lookups.declarations.redirected(
                    &model.lexical,
                    Position::from(u32::try_from(function).unwrap_or(u32::MAX)),
                    code,
                );
                let span = crate::fixtures::contracts::scopes().span_of(tree, scope);
                let text = source
                    .get(
                        usize::try_from(u32::from(span.start)).unwrap_or(0)
                            ..usize::try_from(u32::from(span.end)).unwrap_or(0),
                    )
                    .unwrap_or_default();
                answer = text.lines().next().unwrap_or_default();
            }
        },
    );
    // A test-only rendering: the source is static, so its line is.
    Box::leak(answer.to_owned().into_boxed_str())
}

/// Exercise the production port against a parsed module with known bindings.
fn check(service: &impl ModelDeclarationsServicePort) {
    let mut fixture = ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit));
    let parsed = model_view::module("def f():\n    global x\n    x = 1\n", fixture.settings);
    let indexed = IndexedModel::new(&mut fixture, &parsed);
    let mut file = indexed.view(&mut fixture, FileId::from(0));
    let read = file.semantics(ModelPart::Lexical);
    let model = read.model;
    let function = Position::from(1);
    let at = Position::from(
        u32::try_from(
            model
                .lexical
                .class
                .iter()
                .rposition(|class| *class == NodeClass::Name)
                .expect("assignment target"),
        )
        .expect("position"),
    );
    let name = crate::fixtures::contracts::scopes().name_of(&model.lexical, at);
    let module = crate::domain::model_lexical::constants::MODULE;
    assert_eq!(
        service.lexical_scope(&model.lexical, read.tree, at),
        function
    );
    assert_eq!(service.function_around(&model.lexical, function), module);
    assert_eq!(
        service.redirect_of(&model.lexical, function, name),
        RedirectTarget::Redirected(ScopeRedirect::Global)
    );
    assert_eq!(service.redirected(&model.lexical, function, name), module);
    assert_eq!(
        service.binding_scope(&model.lexical, read.tree, at, name),
        module
    );
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::fixtures::contracts::scopes(),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    cases::run(NAMESPACES, Word::Succeeds, |input| Ok(bound_in(input)));
}
