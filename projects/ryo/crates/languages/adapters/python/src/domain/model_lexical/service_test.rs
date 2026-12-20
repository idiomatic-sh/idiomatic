//! The `lexical` service's cases: what a class of node is to the name rules, on values, and the scope a node of a parsed
//! source is evaluated in.
use super::interface::{BuildLexicalServicePort as _, ModelLexicalServicePort};
use super::types::{LexicalModel, NodeClass, ScopeForm, ScopeOpening, SyntaxForm};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model_names::interface::InternNamesServicePort;
use crate::domain::model_names::types::{NameCode, NameTable};

use crate::domain::model_view::types::ModelPart;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::library as model_view;
use crate::outbound::syntax::fixtures::library::ModelFixture;
use ryo_language::FileId;
use ryo_language::NameText;
use ryo_language::Position;
use std::cell::RefCell;

/// What a row asks.
type Input = Question;
/// What a row expects.
type Value = Answer;

/// A class of node, or a source whose scopes are asked.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// What a class of node is.
    Class(NodeClass),
    /// The class of the scope each name expression of the source is evaluated in, in source order.
    Scopes(&'static str),
    /// Import facts and interner order when supplied with a replacement interner.
    Wildcard,
}

/// What the class is, or the classes of the scopes.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Answer {
    /// How the class opens a namespace, and whether it is a statement or an expression.
    Class(Option<ScopeForm>, SyntaxForm),
    /// The classes of the scopes.
    Scopes(&'static [NodeClass]),
    /// Module, imported name, head, and the matching hazard's name.
    Wildcard(NameCode, NameCode, NameCode, NameCode),
}
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_function_is_a_statement_that_opens_a_function_scope"),
        word: Word::Succeeds,
        input: || Question::Class(NodeClass::FunctionDef),
        expect: Expect::Value(Answer::Class(
            Some(ScopeForm::Function),
            SyntaxForm::Statement,
        )),
    },
    Case {
        name: CaseName("a_set_comprehension_is_an_expression_that_opens_a_comprehension_scope"),
        word: Word::Succeeds,
        input: || Question::Class(NodeClass::SetComp),
        expect: Expect::Value(Answer::Class(
            Some(ScopeForm::Comprehension),
            SyntaxForm::Expression,
        )),
    },
    Case {
        name: CaseName("a_parameter_opens_nothing_and_is_neither"),
        word: Word::Succeeds,
        input: || Question::Class(NodeClass::Parameter),
        expect: Expect::Value(Answer::Class(None, SyntaxForm::Neither)),
    },
    Case {
        name: CaseName(
            "a_default_a_decorator_and_a_first_iterable_are_evaluated_around_their_scope",
        ),
        word: Word::Succeeds,
        input: || {
            Question::Scopes(
                "@deco\ndef f(a=default):\n    return [inner for inner in outer if inner]\n",
            )
        },
        expect: Expect::Value(Answer::Scopes(&[
            NodeClass::Module,
            NodeClass::Module,
            NodeClass::ListComp,
            NodeClass::ListComp,
            NodeClass::FunctionDef,
            NodeClass::ListComp,
        ])),
    },
    Case {
        name: CaseName("a_wildcard_uses_the_linked_interner_and_records_its_hazard"),
        word: Word::Succeeds,
        input: || Question::Wildcard,
        expect: Expect::Value(Answer::Wildcard(
            NameCode(41),
            NameCode(42),
            NameCode(42),
            crate::domain::model_names::constants::NO_NAME,
        )),
    },
];

/// Gives the module and star distinguishable codes, recording their order.
#[derive(Clone)]
struct ImportNames<'a>(&'a RefCell<Vec<String>>);

impl InternNamesServicePort for ImportNames<'_> {
    fn intern(&self, _table: &mut NameTable, text: NameText<'_>) -> NameCode {
        let value = <&str>::from(text);
        self.0.borrow_mut().push(value.to_owned());
        match value {
            "source" => NameCode(41),
            "*" => NameCode(42),
            _ => NameCode(43),
        }
    }
}

fn subject(service: &impl ModelLexicalServicePort, input: Input) -> Value {
    match input {
        Question::Class(class) => Answer::Class(
            Option::from(service.scope_form(class)),
            service.syntax_form(class),
        ),
        Question::Wildcard => {
            let calls = RefCell::new(Vec::new());
            let builder = super::factory::new(ImportNames(&calls), QuietKit);
            let mut model = LexicalModel::default();
            let mut names = NameTable::default();
            model_view::viewed(
                &mut ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit)),
                "from source import *\n",
                FileId::from(0),
                &mut |view| {
                    builder.build(&mut model, &mut names, view.tree);
                },
            );
            assert!(
                calls
                    .borrow()
                    .windows(3)
                    .any(|slice| slice == ["source", "*", "*"])
            );
            let ([origin], [hazard]) = (model.imports.as_slice(), model.hazards.as_slice()) else {
                panic!("expected a single wildcard import and hazard");
            };
            assert_eq!(origin.at, hazard.at);
            Answer::Wildcard(origin.module, origin.name, origin.head, hazard.name)
        }
        Question::Scopes(source) => {
            let mut scopes = Vec::new();
            model_view::viewed(
                &mut ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit)),
                source,
                FileId::from(0),
                &mut |view| {
                    let lexical = &view.semantics(ModelPart::Lexical).model.lexical;
                    for (number, class) in lexical.class.iter().enumerate() {
                        if *class == NodeClass::Name {
                            let scope = service.scope_at(
                                lexical,
                                Position::from(u32::try_from(number).unwrap_or(u32::MAX)),
                            );
                            scopes.push(
                                lexical
                                    .class
                                    .get(usize::try_from(u32::from(scope)).unwrap_or(usize::MAX))
                                    .copied()
                                    .unwrap_or_default(),
                            );
                        }
                    }
                },
            );
            Answer::Scopes(Box::leak(scopes.into_boxed_slice()))
        }
    }
}

fn check(service: &impl ModelLexicalServicePort) {
    assert_eq!(
        service.scope_form(NodeClass::ClassDef),
        ScopeOpening::Opens(ScopeForm::Class)
    );
    assert_eq!(
        service.syntax_form(NodeClass::ClassDef),
        SyntaxForm::Statement
    );
    assert_eq!(
        service.scope_form(NodeClass::Lambda),
        ScopeOpening::Opens(ScopeForm::Lambda)
    );
    assert_eq!(
        service.syntax_form(NodeClass::Lambda),
        SyntaxForm::Expression
    );
}
#[test]
fn succeeds() {
    let service = crate::fixtures::contracts::scopes();
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}
