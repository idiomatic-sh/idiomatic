//! The original text glob and regex acceptance examples exercise real bindings and owned patterns.
#![cfg(test)]
use crate::{
    compare::interface::CompareServicePort as _, compare::types::Function,
    compare::types::FunctionItems, compare::types::LiteralText, compare::types::PredicateOutcome,
    operator_catalog::errors::OperatorFault,
};
use instrumentation::Off;

const CONTRACT: &str =
    "crates/ryo/crates/matching/src/inbound/use_cases/matching/fixtures/contract.rs";
const FEATURE: &str =
    "crates/ryo/crates/matching/src/inbound/use_cases/matching/acceptance.feature";

#[test]
fn matching_contract_cases() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    for (label, patterns, subject, expected) in [
        (
            "text_set_uses_interpreter_for_whole_set",
            &["literal", "a?c"][..],
            "aéc",
            true,
        ),
        ("text_set_negative", &["literal", "a?c"][..], "aééc", false),
        ("text_set_empty", &[][..], "anything", false),
    ] {
        let authored = patterns
            .iter()
            .map(|pattern| LiteralText::from((*pattern).to_owned()))
            .collect::<Vec<_>>();
        let bound = compare.bind_globs(&authored).expect("text glob set binds");
        crate::cases::check(
            CONTRACT,
            label,
            &expected,
            &(PredicateOutcome::from((&bound, subject.as_bytes().into()))
                == PredicateOutcome::Holds),
        );
    }
    let nested = format!("{}a{}", "{".repeat(300), "}".repeat(300));
    let deep = compare
        .bind_globs(&[nested.into()])
        .expect("interpreter handles deep nesting");
    crate::cases::check(
        CONTRACT,
        "text_compiler_limit_keeps_semantics",
        &PredicateOutcome::Holds,
        &PredicateOutcome::from((&deep, b"a".as_slice().into())),
    );
    let owned = {
        let authored = vec![String::from("a?c").into()];
        compare
            .bind_globs(&authored)
            .expect("bound matcher owns its pattern")
    };
    crate::cases::check(
        CONTRACT,
        "text_interpreter_owns_authored_pattern",
        &PredicateOutcome::Holds,
        &PredicateOutcome::from((&owned, "aéc".as_bytes().into())),
    );
}

#[test]
fn matching_examples() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    for (name, function, pattern, subject, answer) in [
        ("regex-positive", Function::Matches, "^ok$", "ok", true),
        (
            "regex-negative",
            Function::Matches,
            "^ok$",
            "prefix ok",
            false,
        ),
        (
            "text-star-crosses-separator",
            Function::GlobAny,
            "src/*.rs",
            "src/a/b.rs",
            true,
        ),
        (
            "text-question-negative",
            Function::GlobAny,
            "a?c",
            "aééc",
            false,
        ),
        (
            "text-malformed-brace-literal",
            Function::GlobAny,
            "{a",
            "{a",
            true,
        ),
    ] {
        let compiled = compare
            .bind(function, pattern.as_bytes().into())
            .expect("valid input");
        crate::cases::check(
            FEATURE,
            name,
            &answer,
            &(PredicateOutcome::from((&compiled, subject.as_bytes().into()))
                == PredicateOutcome::Holds),
        );
    }
    let refused = matches!(
        compare.bind(Function::Matches, b"[".as_slice().into()),
        Err(OperatorFault::InvalidPattern(_))
    );
    crate::cases::check(FEATURE, "invalid-regex", &true, &refused);
}

#[test]
fn a_set_of_authored_globs_keeps_its_polarity() {
    const GLOB: &str = "crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/glob/item_test.rs";
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    for (name, patterns, subject, negated) in [
        (
            "a_double_star_crosses_directories",
            &["**/*.rs"][..],
            "src/a/b.rs",
            false,
        ),
        (
            "an_empty_collection_keeps_the_row_for_not_glob_any",
            &[][..],
            "a.rs",
            true,
        ),
    ] {
        let authored = patterns
            .iter()
            .map(|entry| LiteralText::from((*entry).to_owned()))
            .collect::<Vec<_>>();
        let compiled = compare.bind_globs(&authored).expect("text globs");
        let verdict = PredicateOutcome::from((&compiled, subject.as_bytes().into()))
            == PredicateOutcome::Holds;
        crate::cases::check(GLOB, name, &true, &(verdict != negated));
    }
}

#[test]
fn invalid_regex_keeps_the_original_pattern_and_compiler_reason() {
    let refusal =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off)
            .bind(Function::Matches, b"[".as_slice().into())
            .expect_err("unclosed class");
    let display = refusal.to_string();
    crate::cases::check(
        "crates/ryo/crates/matching/src/domain/matching/service_test.rs",
        "invalid_regex",
        &true,
        &(display.contains('[') && display.contains("unclosed character class")),
    );
}
