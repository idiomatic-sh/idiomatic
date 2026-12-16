//! Historical scalar inputs retained against the selected build-139 executor.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem as _, PredicateInput};
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use crate::compare::concepts::glob_pattern::types::{GlobText, TextGlobProgram};
use crate::compare::service_test::registration::test::ScalarCase;
use crate::compare::types::LiteralText;
use crate::{
    compare::interface::CompareServicePort as _, compare::types::Function,
    compare::types::FunctionItems, compare::types::PredicateOutcome,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use regex::bytes::RegexSet;
use std::sync::Arc;

#[test]
fn matching_fixtures_contract_rows() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    for (label, left, right, expected) in [
        (
            "text_star_crosses_separator",
            "src/a/b.rs",
            "src/*.rs",
            PredicateOutcome::Holds,
        ),
        (
            "text_star_crosses_newlines",
            "a\nb",
            "a*b",
            PredicateOutcome::Holds,
        ),
        (
            "text_question_consumes_unicode_character",
            "aéc",
            "a?c",
            PredicateOutcome::Holds,
        ),
        (
            "text_question_does_not_consume_two_characters",
            "aééc",
            "a?c",
            PredicateOutcome::Fails,
        ),
        (
            "text_directory_star_zero_segments",
            "src/lib.rs",
            "src/**/lib.rs",
            PredicateOutcome::Holds,
        ),
        (
            "text_directory_star_requires_complete_segment",
            "src/xlib.rs",
            "src/**/lib.rs",
            PredicateOutcome::Fails,
        ),
        (
            "text_negated_class_refuses_member",
            "bx",
            "[!a-c]x",
            PredicateOutcome::Fails,
        ),
        (
            "text_escape_preserves_star_literal",
            "a*",
            "a\\*",
            PredicateOutcome::Holds,
        ),
        (
            "text_escape_refuses_wildcard_interpretation",
            "ab",
            "a\\*",
            PredicateOutcome::Fails,
        ),
        (
            "text_braces_nest",
            "cx",
            "{a,{b,c}}x",
            PredicateOutcome::Holds,
        ),
        (
            "text_empty_alternative",
            "",
            "{a,}",
            PredicateOutcome::Holds,
        ),
        (
            "malformed_text_brace_is_literal",
            "{a",
            "{a",
            PredicateOutcome::Holds,
        ),
        (
            "malformed_text_brace_refuses_other_text",
            "a",
            "{a",
            PredicateOutcome::Fails,
        ),
    ] {
        let bound = compare
            .bind(Function::GlobAny, right.as_bytes().into())
            .expect("captured literal binds");
        let actual = PredicateOutcome::from((&bound, left.as_bytes().into()));
        crate::cases::check(
            "crates/ryo/crates/matching/src/inbound/use_cases/matching/fixtures/contract.rs",
            label,
            &expected,
            &actual,
        );
    }
}
#[test]
fn matching_use_case_test_rows() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    for (label, left, right, expected) in [
        (
            "text_glob_crosses_separator",
            "src/a/b.rs",
            "src/*.rs",
            PredicateOutcome::Holds,
        ),
        (
            "text_glob_keeps_unicode_question_semantics",
            "aéc",
            "a?c",
            PredicateOutcome::Holds,
        ),
        ("text_glob_negative", "aééc", "a?c", PredicateOutcome::Fails),
        (
            "text_glob_literal_malformed_syntax",
            "{a",
            "{a",
            PredicateOutcome::Holds,
        ),
    ] {
        let bound = compare
            .bind(Function::GlobAny, right.as_bytes().into())
            .expect("captured literal binds");
        let actual = PredicateOutcome::from((&bound, left.as_bytes().into()));
        crate::cases::check(
            "crates/ryo/crates/matching/src/inbound/use_cases/matching/use_case_test.rs",
            label,
            &expected,
            &actual,
        );
    }
}
#[test]
fn domain_comparing_collections_comparisons_glob_item_test_rows() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    for (label, left, right, expected) in [
        (
            "a_star_crosses_directories_as_today",
            "src/a/b.rs",
            "src/*.rs",
            PredicateOutcome::Holds,
        ),
        (
            "a_double_star_slash_between_names_may_be_no_directory",
            "src/lib.rs",
            "src/**/lib.rs",
            PredicateOutcome::Holds,
        ),
        (
            "a_double_star_slash_keeps_the_names_whole",
            "src/xlib.rs",
            "src/**/lib.rs",
            PredicateOutcome::Fails,
        ),
        (
            "stars_around_a_word_find_it_anywhere",
            "// first TODO later",
            "{*TODO*,*FIXME*}",
            PredicateOutcome::Holds,
        ),
        (
            "a_class_of_digits_takes_a_digit",
            "131072i32",
            "[0-9][0-9][0-9][0-9][0-9][0-9]*",
            PredicateOutcome::Holds,
        ),
        (
            "a_class_of_digits_does_not_take_a_letter",
            "13107x",
            "[0-9][0-9][0-9][0-9][0-9][0-9]*",
            PredicateOutcome::Fails,
        ),
        (
            "a_negated_class_takes_what_it_does_not_list",
            "ab",
            "[!0-9]b",
            PredicateOutcome::Holds,
        ),
        (
            "braces_are_alternatives",
            "if-expr",
            "{if-expr,match-expr}",
            PredicateOutcome::Holds,
        ),
        (
            "a_double_star_slash_may_be_no_directory",
            "adapter.rs",
            "**/adapter.rs",
            PredicateOutcome::Holds,
        ),
        (
            "a_name_outside_the_braces_is_no_match",
            "loop-expr",
            "{if-expr,match-expr}",
            PredicateOutcome::Fails,
        ),
        (
            "a_brace_inside_a_class_is_a_character_not_an_alternative",
            "a @{case} b",
            "a @[{]case[}] b",
            PredicateOutcome::Holds,
        ),
        (
            "groups_may_nest_and_follow_one_another",
            "a_x_d",
            "{{a,b}_{x,y},c}_{d,e}",
            PredicateOutcome::Holds,
        ),
        (
            "a_backslash_makes_the_next_character_itself",
            "C:\\cache",
            "?:\\\\*",
            PredicateOutcome::Holds,
        ),
    ] {
        let bound = compare
            .bind(Function::GlobAny, right.as_bytes().into())
            .expect("captured literal binds");
        let actual = PredicateOutcome::from((&bound, left.as_bytes().into()));
        crate::cases::check(
            "crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/glob/item_test.rs",
            label,
            &expected,
            &actual,
        );
    }
}

#[test]
fn function_contract() {
    let kit = Recorder::default();
    crate::cases::check_function(
        &super::factory::new(
            kit.clone(),
            crate::compare::concepts::glob_matching::factory::new(
                kit.clone(),
                crate::compare::concepts::glob_pattern::factory::new(kit.clone()),
            ),
        ),
        &crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &kit), kit.clone()),
        &kit,
        Function::GlobAny,
        &ScalarCase::Predicate {
            right: b"src/*.rs",
            accepted: &[b"src/items.rs"],
            rejected: &[b"src/items.js"],
        },
    );
}

#[test]
fn bound_glob_reuses_unicode_classes_across_subjects() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let bound = compare
        .bind(Function::GlobAny, "*a[è-ê][!😀-😂]".as_bytes().into())
        .expect("Unicode class pattern binds");
    for (subject, expected) in [
        ("aé中", PredicateOutcome::Holds),
        ("aé😁", PredicateOutcome::Fails),
        ("a中aaê😃", PredicateOutcome::Holds),
        ("aë中", PredicateOutcome::Fails),
        ("aé", PredicateOutcome::Fails),
        ("aé\0", PredicateOutcome::Holds),
    ] {
        assert_eq!(
            PredicateOutcome::from((&bound, subject.as_bytes().into())),
            expected,
            "{subject:?}"
        );
    }
}

#[test]
fn the_selected_compiler_receives_the_complete_alternative_list() {
    struct Replacement;
    impl GlobMatchingServicePort for Replacement {
        fn compile_globs<'a>(
            &self,
            patterns: impl IntoIterator<Item = GlobText<'a>>,
        ) -> TextGlobProgram {
            assert_eq!(
                patterns
                    .into_iter()
                    .map(|pattern| pattern.0)
                    .collect::<Vec<_>>(),
                ["a?c", "*.rs"]
            );
            TextGlobProgram {
                compiled: RegexSet::new(["^substituted$"]).expect("literal pattern"),
                interpreted: Arc::from([]),
            }
        }
    }
    let item = super::factory::new(Recorder::default(), Replacement);
    let alternatives = ["a?c", "*.rs"].map(|text| LiteralText::from(String::from(text)));
    let FunctionResult::Bound(bound) = item
        .apply(FunctionInput::Bind(PredicateInput::Alternatives(
            &alternatives,
        )))
        .expect("valid glob list")
    else {
        panic!("binding must produce a predicate");
    };
    assert_eq!(
        PredicateOutcome::from((&bound, b"substituted".as_slice().into())),
        PredicateOutcome::Holds
    );
    assert_eq!(
        PredicateOutcome::from((&bound, b"abc".as_slice().into())),
        PredicateOutcome::Fails
    );
    assert_eq!(
        PredicateOutcome::from((&bound, b"lib.rs".as_slice().into())),
        PredicateOutcome::Fails
    );
}
