//! The observation describes the standard mini-language, not a custom value's `__format__`.
use super::fixtures;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::format_syntax::types::FormatCharacter;
use crate::domain::model::types::TextBuffer;
use crate::domain::model_names::types::FixedWords;
use crate::domain::spec_facts::types::OwnedFields;
use crate::domain::standard_format_spec::interface::{
    StandardFormatSpecProjectionServicePort as _, StandardFormatSpecServicePort,
};
use crate::domain::standard_format_spec::types::{
    ConversionChoice, FStringInput, FormatSpecText, PresentationCharacter, StandardSpecOutcome,
};
use crate::fixtures::SyntaxFixture;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::{Positions, node};
use ruff_python_ast::PySourceType;
use ruff_python_parser::ParseOptions;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TreesServicePort as FileTrees;

/// Which scenario a row runs.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// The `static_clauses_and_unicode_fill_are_recognized` scenario.
    StaticClausesAndUnicodeFillAreRecognized,
    /// The `unsupported_type_is_distinct_from_other_structural_error` scenario.
    UnsupportedTypeIsDistinctFromOtherStructuralError,
    /// The `dynamic_outer_is_deferred_but_nested_specs_can_be_observed_separately` scenario.
    DynamicOuterIsDeferredButNestedSpecsCanBeObservedSeparately,
    /// The `zero_coercion_is_version_bound` scenario.
    ZeroCoercionIsVersionBound,
}
/// What a row is given.
type Input = Given;
/// What the scenario observed, each check in order, joined by `|`.
type Value = &'static str;
/// A scenario is never refused.
type Failure = ();

/// The rows of this group's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("static_clauses_and_unicode_fill_are_recognized"),
        word: Word::Succeeds,
        input: || Given::StaticClausesAndUnicodeFillAreRecognized,
        expect: Expect::Value(
            "Recognized|Recognized|Recognized|Recognized|Recognized|Recognized|Recognized|Recognized|Recognized",
        ),
    },
    Case {
        name: CaseName("unsupported_type_is_distinct_from_other_structural_error"),
        word: Word::Succeeds,
        input: || Given::UnsupportedTypeIsDistinctFromOtherStructuralError,
        expect: Expect::Value(
            "InvalidType(PresentationCharacter('z'))|InvalidType(PresentationCharacter('y'))|InvalidType(PresentationCharacter('}'))|OtherError|OtherError|OtherError|InvalidType(PresentationCharacter('q'))|InvalidType(PresentationCharacter('²'))",
        ),
    },
    Case {
        name: CaseName("dynamic_outer_is_deferred_but_nested_specs_can_be_observed_separately"),
        word: Word::Succeeds,
        input: || Given::DynamicOuterIsDeferredButNestedSpecsCanBeObservedSeparately,
        expect: Expect::Value("Dynamic|InvalidType(PresentationCharacter('y'))"),
    },
    Case {
        name: CaseName("zero_coercion_is_version_bound"),
        word: Word::Succeeds,
        input: || Given::ZeroCoercionIsVersionBound,
        expect: Expect::Value("InvalidType(PresentationCharacter('z'))|Recognized"),
    },
];

/// Runs the scenario the row names.
fn subject(given: Input) -> &'static str {
    let observed = match given {
        Given::StaticClausesAndUnicodeFillAreRecognized => {
            fixtures::static_clauses_and_unicode_fill_are_recognized()
        }
        Given::UnsupportedTypeIsDistinctFromOtherStructuralError => {
            fixtures::unsupported_type_is_distinct_from_other_structural_error()
        }
        Given::DynamicOuterIsDeferredButNestedSpecsCanBeObservedSeparately => {
            fixtures::dynamic_outer_is_deferred_but_nested_specs_can_be_observed_separately()
        }
        Given::ZeroCoercionIsVersionBound => fixtures::zero_coercion_is_version_bound(),
    };
    Box::leak(observed.into_boxed_str())
}

/// Check the grammar, projected vocabulary and the actual interpolation row.
fn check<S>(service: &S)
where
    S: StandardFormatSpecServicePort,
{
    let target = fixtures::target(11);
    let outcome = StandardSpecOutcome::InvalidType(PresentationCharacter('y'));
    let label = NameText::from("invalid-type");
    assert_eq!(
        service.recognize(FormatSpecText("*^30y"), false.into(), target),
        outcome
    );
    assert_eq!(service.label(outcome), label);
    let dictionaries = crate::fixtures::contracts::dictionaries();
    let mut words = Dictionaries::layer(&dictionaries, &FrozenDictionary::default());
    let converted = Symbol::from(u32::from(
        dictionaries.intern(&mut words, TextBytes::from(b"r".as_slice())),
    ));
    let invalid = Symbol::from(u32::from(
        dictionaries.intern(&mut words, TextBytes::from(b"y".as_slice())),
    ));
    let conversion = ConversionChoice::Explicit(FormatCharacter('r'));
    assert_eq!(service.conversion_word(&mut words, conversion), converted);
    assert_eq!(service.invalid_type_word(&mut words, outcome), invalid);
    let source = "f'{x:03d}'\n";
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let table = FileTrees::empty(&crate::fixtures::contracts::trees());
    let walked = SyntaxFixture::new(source, parsed.syntax(), table);
    let file = walked.file();
    let input = FStringInput {
        syntax: &file,
        target,
        owned: &mut OwnedFields::default(),
        memo: &mut FixedWords::default(),
        text: &mut TextBuffer::default(),
    };
    let expected = Positions(vec![node(2)]);
    let mut rows = Positions::default();
    assert_ne!(rows, expected);
    S::Projection::from((service, &mut rows)).fstring_rows(input, &mut words);
    assert_eq!(rows, expected);
}
#[test]
fn succeeds() {
    let nodes = crate::fixtures::contracts::nodes();
    check(&super::super::super::factory::new(
        crate::fixtures::contracts::spelling(),
        nodes.clone(),
        crate::domain::spec_facts::factory::new(nodes, QuietKit),
        crate::domain::literal_facts::factory::new(
            crate::fixtures::contracts::spelling(),
            crate::fixtures::contracts::nodes(),
            QuietKit,
        ),
        QuietKit,
    ));

    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
