//! The `refinements` service's cases, on values alone: the word each declaration and each kind of parameter is carried as.
use super::constants::{POSITIONAL, RECEIVER, VARIADIC};
use super::interface::RefinementsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::refinements::types::Declared;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use strum::IntoEnumIterator as _;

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
type Value = Cow<'static, [&'static str]>;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_declaration_is_carried_as_its_own_word"),
        word: Word::Succeeds,
        input: || Scenario::Declarations,
        expect: Expect::Value(Cow::Borrowed(&[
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
        ])),
    },
    Case {
        name: CaseName("each_parameter_pairs_its_shared_kind_with_its_rust_spelling"),
        word: Word::Succeeds,
        input: || Scenario::Parameters,
        expect: Expect::Value(Cow::Borrowed(&[
            "receiver",
            "receiver",
            "positional",
            "positional",
            "variadic-positional",
            "variadic",
        ])),
    },
];

fn subject(scenario: Input) -> Value {
    let log = LeafLog::default();
    let reader = super::factory::new(log.clone());
    let words: Vec<&'static str> = match scenario {
        Scenario::Declarations => Declared::iter()
            .map(|declared| <&str>::from(reader.refinement_name(declared)))
            .collect(),
        Scenario::Parameters => [RECEIVER, POSITIONAL, VARIADIC]
            .into_iter()
            .flat_map(|(kind, word)| [<&str>::from(kind), word])
            .collect(),
    };
    let expected_calls = match scenario {
        Scenario::Declarations => words.len(),
        Scenario::Parameters => 0,
    };
    assert_eq!(
        log.0.load(Ordering::Relaxed),
        expected_calls,
        "one selected leaf per declaration"
    );
    Cow::Owned(words)
}

fn check(service: &impl RefinementsServicePort) {
    assert_eq!(
        service.refinement_name(Declared::ExternCrate),
        ryo_language::NameText::from("extern-crate")
    );
    let spellings = [
        (Declared::Function, "function"),
        (Declared::Struct, "struct"),
        (Declared::Enum, "enum"),
        (Declared::Trait, "trait"),
        (Declared::Variable, "variable"),
        (Declared::Const, "const"),
        (Declared::Static, "static"),
        (Declared::Module, "module"),
        (Declared::TypeAlias, "type-alias"),
        (Declared::Union, "union"),
        (Declared::MacroRules, "macro-rules"),
        (Declared::Macro, "macro"),
        (Declared::Method, "method"),
        (Declared::AssociatedFunction, "associated-function"),
        (Declared::Variant, "variant"),
        (Declared::Field, "field"),
        (Declared::TupleField, "tuple-field"),
        (Declared::TypeParameter, "type-parameter"),
        (Declared::LifetimeParameter, "lifetime-parameter"),
        (Declared::ConstParameter, "const-parameter"),
        (Declared::Use, "use"),
        (Declared::ExternCrate, "extern-crate"),
        (Declared::Implementation, "impl"),
        (Declared::Label, "label"),
    ];
    assert_eq!(spellings.len(), Declared::iter().count());
    for (declared, expected) in spellings {
        assert_eq!(
            service.refinement_name(declared),
            ryo_language::NameText::from(expected),
            "{declared:?}"
        );
    }
    assert_eq!(POSITIONAL.1, "positional");
    assert_eq!(RECEIVER.1, "receiver");
    assert_eq!(VARIADIC.1, "variadic");
}

#[test]
fn succeeds() {
    check(&super::factory::new(LeafLog::default()));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// The reader must offer each lookup to the selecting worker, without an unconditional span.
#[derive(Clone, Debug, Default)]
struct LeafLog(Arc<AtomicUsize>);

impl Instruments for LeafLog {
    type Start = ();
    fn enter(&self, _point: PointName) {
        panic!("unexpected unconditional refinement clock")
    }
    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {
        panic!("unexpected unconditional refinement completion")
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        assert_eq!(
            point,
            PointName::from(
                "ryo_rust::domain::refinements::service::RefinementsService.refinement_name"
            ),
            "refinement lookup point"
        );
        let _previous = self.0.fetch_add(1, Ordering::Relaxed);
        operation()
    }
}
