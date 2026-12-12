//! The `refinements` service's cases, on values alone: the word each declaration and each kind of parameter is carried as.

use super::constants::{POSITIONAL, RECEIVER, VARIADIC};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::refinements::interface::Refinements as _;
use crate::domain::refinements::service::RefinementsService;
use crate::domain::refinements::types::Declared;

/// What a row of the cases asks of the refinements.
#[derive(Clone, Copy)]
enum Scenario {
    /// The word of every kind of declaration, in the order of `Declared`.
    Declarations,
    /// The shared kind and Rust spelling of each parameter.
    Parameters,
}

/// What a row of the cases asks of the refinements.
type Input = Scenario;
/// The words, one for each thing asked.
type Value = &'static [&'static str];
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_declaration_is_carried_as_its_own_word"),
        word: Word::Succeeds,
        input: || Scenario::Declarations,
        expect: Expect::Value(&[
            "function",
            "struct",
            "enum",
            "trait",
            "variable",
            "const",
            "static",
            "module",
            "type-alias",
            "union",
            "macro-rules",
            "macro",
            "method",
            "associated-function",
            "variant",
            "field",
            "tuple-field",
            "type-parameter",
            "lifetime-parameter",
            "const-parameter",
            "use",
            "extern-crate",
            "impl",
            "label",
        ]),
    },
    Case {
        name: CaseName("each_parameter_pairs_its_shared_kind_with_its_rust_spelling"),
        word: Word::Succeeds,
        input: || Scenario::Parameters,
        expect: Expect::Value(&[
            "receiver",
            "receiver",
            "positional",
            "positional",
            "variadic-positional",
            "variadic",
        ]),
    },
];

fn subject(scenario: Input) -> Value {
    let words: Vec<&'static str> = match scenario {
        Scenario::Declarations => [
            Declared::Function,
            Declared::Struct,
            Declared::Enum,
            Declared::Trait,
            Declared::Variable,
            Declared::Const,
            Declared::Static,
            Declared::Module,
            Declared::TypeAlias,
            Declared::Union,
            Declared::MacroRules,
            Declared::Macro,
            Declared::Method,
            Declared::AssociatedFunction,
            Declared::Variant,
            Declared::Field,
            Declared::TupleField,
            Declared::TypeParameter,
            Declared::LifetimeParameter,
            Declared::ConstParameter,
            Declared::Use,
            Declared::ExternCrate,
            Declared::Implementation,
            Declared::Label,
        ]
        .into_iter()
        .map(|declared| <&str>::from(RefinementsService.refinement_name(declared)))
        .collect(),
        Scenario::Parameters => [RECEIVER, POSITIONAL, VARIADIC]
            .into_iter()
            .flat_map(|(kind, word)| [<&str>::from(kind), word])
            .collect(),
    };
    Box::leak(words.into_boxed_slice())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
