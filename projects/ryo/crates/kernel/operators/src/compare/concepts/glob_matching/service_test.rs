//! Check the compiled selection and interpreter on every historical globbing input.
use super::interface::GlobMatchingServicePort;
use crate::compare::concepts::glob_pattern::interface::GlobPatternServicePort as _;
use crate::compare::concepts::glob_pattern::types::{
    AuthoredGlob, GlobIndex, GlobMatch, GlobText, OwnedGlobText, Subject, TextGlobProgram,
};
use crate::compare::types::{BoundComparison, LiteralText};
use crate::{compare::interface::CompareServicePort as _, compare::types::PredicateOutcome};
use instrumentation::recording::Recorder;
use std::sync::Arc;

/// Original labels, subjects, patterns and expected verdicts.
const CASES: &[(&str, &str, &str, PredicateOutcome)] = &[
    (
        "text_that_looks_like_a_parent_path_keeps_its_last_dot",
        "..",
        "*.",
        PredicateOutcome::Holds,
    ),
    (
        "a_backslash_subject_is_not_a_forward_slash_path",
        "a\\b",
        "a/b",
        PredicateOutcome::Fails,
    ),
    (
        "literal_alternatives_keep_empty_members",
        "prepost",
        "pre{,é}post",
        PredicateOutcome::Holds,
    ),
    (
        "empty_alternatives_match_empty_text",
        "",
        "{a,}",
        PredicateOutcome::Holds,
    ),
    (
        "nested_empty_alternatives_match_empty_text",
        "",
        "{a,{b,}}",
        PredicateOutcome::Holds,
    ),
    (
        "a_single_alternative_does_not_invent_an_empty_member",
        "prepost",
        "pre{é}post",
        PredicateOutcome::Fails,
    ),
    (
        "nested_alternatives_do_not_invent_an_empty_member",
        "",
        "{a,{b}}",
        PredicateOutcome::Fails,
    ),
    (
        "ordinary_stars_keep_unicode_subjects",
        "aé/b",
        "a*b",
        PredicateOutcome::Holds,
    ),
    (
        "ordinary_stars_cross_newlines",
        "a\nb",
        "a*b",
        PredicateOutcome::Holds,
    ),
    (
        "malformed_braces_retain_literal_matching",
        "{a",
        "{a",
        PredicateOutcome::Holds,
    ),
    (
        "question_marks_take_unicode_characters",
        "aéc",
        "a?c",
        PredicateOutcome::Holds,
    ),
    (
        "a_star_crosses_directories",
        "src/a/b.rs",
        "src/*.rs",
        PredicateOutcome::Holds,
    ),
    (
        "a_double_star_slash_may_be_no_directory",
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
        "a_question_mark_is_one_character",
        "abc",
        "a?c",
        PredicateOutcome::Holds,
    ),
    (
        "a_class_takes_one_of_its_range",
        "bx",
        "[a-c]x",
        PredicateOutcome::Holds,
    ),
    (
        "a_negated_class_refuses_its_range",
        "bx",
        "[!a-c]x",
        PredicateOutcome::Fails,
    ),
    (
        "a_bracket_right_after_the_opening_is_a_member",
        "]",
        "[]]",
        PredicateOutcome::Holds,
    ),
    (
        "a_backslash_makes_a_star_itself",
        "a*",
        "a\\*",
        PredicateOutcome::Holds,
    ),
    (
        "an_escaped_star_matches_no_run",
        "ab",
        "a\\*",
        PredicateOutcome::Fails,
    ),
    (
        "one_alternative_of_a_group_matches",
        "src/b.rs",
        "src/{a,b}.rs",
        PredicateOutcome::Holds,
    ),
    (
        "no_alternative_of_a_group_differs",
        "src/c.rs",
        "src/{a,b}.rs",
        PredicateOutcome::Fails,
    ),
    (
        "groups_may_follow_one_another",
        "bd",
        "{a,b}{c,d}",
        PredicateOutcome::Holds,
    ),
    (
        "groups_may_nest",
        "cx",
        "{a,{b,c}}x",
        PredicateOutcome::Holds,
    ),
    (
        "a_brace_inside_a_class_is_a_member",
        "{x",
        "[{]x",
        PredicateOutcome::Holds,
    ),
    (
        "a_literal_between_classes_is_required_but_class_members_vary",
        "éxpart7",
        "*[]x]part[!a-z]*",
        PredicateOutcome::Holds,
    ),
    (
        "an_optional_directory_and_class_can_start_at_the_root",
        "bfile",
        "**/[ab]file",
        PredicateOutcome::Holds,
    ),
    (
        "a_comma_inside_a_class_splits_no_alternative",
        ",a",
        "{[,]a,b}",
        PredicateOutcome::Holds,
    ),
];
#[test]
fn domain_globbing_service_test_rows() {
    let kit = Recorder::default();
    let functions = super::factory::new(
        kit.clone(),
        crate::compare::concepts::glob_pattern::factory::new(kit.clone()),
    );
    for &(label, left, right, expected) in CASES {
        let bound = functions.compile_globs([GlobText(right)]);
        let interpreted = GlobMatch::from((GlobText(right), Subject(left))) == GlobMatch::Matches;
        let actual =
            PredicateOutcome::from((&bound, left.as_bytes().into())) == PredicateOutcome::Holds;
        assert_eq!(interpreted, actual, "{label}");
        let actual = if actual {
            PredicateOutcome::Holds
        } else {
            PredicateOutcome::Fails
        };
        crate::cases::check(
            "crates/ryo/crates/matching/src/domain/globbing/service_test.rs",
            label,
            &expected,
            &actual,
        );
    }
}
#[test]
fn deep_braces_and_empty_sets_preserve_fallbacks() {
    let kit = Recorder::default();
    let functions = super::factory::new(
        kit.clone(),
        crate::compare::concepts::glob_pattern::factory::new(kit.clone()),
    );
    let nested = format!("{}a{}", "{".repeat(300), "}".repeat(300));
    let compiled = functions.compile_globs([GlobText(nested.as_str())]);
    assert!(!compiled.interpreted.is_empty());
    assert_eq!(
        PredicateOutcome::from((&compiled, b"a".as_slice().into())),
        PredicateOutcome::Holds
    );
    assert_eq!(
        PredicateOutcome::from((&functions.compile_globs([]), b"a".as_slice().into())),
        PredicateOutcome::Fails
    );
}

#[test]
fn compile_globs_records_how_alternatives_were_bound_and_keeps_unicode_matches() {
    let kit = Recorder::default();
    let compare =
        crate::compare::factory::new(crate::run_factory::native_evaluation(&kit), kit.clone());
    for (alternatives, expected) in [
        (vec![], [false, false, false]),
        (vec!["{if-expr,match-expr}"], [true, false, false]),
        (vec!["a?c"], [false, true, false]),
        (vec!["a?c", "{if-expr,match-expr}"], [true, true, false]),
    ] {
        let patterns = alternatives
            .into_iter()
            .map(|text| LiteralText::from(text.to_owned()))
            .collect::<Vec<_>>();
        let bound = compare.bind_globs(&patterns).expect("glob set binds");
        let actual = ["if-expr", "aéc", "aééc"].map(|subject| {
            PredicateOutcome::from((&bound, subject.as_bytes().into())) == PredicateOutcome::Holds
        });
        assert_eq!(actual, expected);
    }
    let snapshot = kit.snapshot().expect("all four compilation paths closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::compare::concepts::glob_matching::service::compile_globs"];
    assert_eq!(point.calls, 4);
    for outcome in ["Empty", "Compiled", "Interpreted", "Mixed"] {
        assert_eq!(point.outcomes[outcome], 1);
    }
}

#[test]
fn compiled_glob_contract() {
    let kit = Recorder::default();
    check(&super::factory::new(
        kit.clone(),
        crate::compare::concepts::glob_pattern::factory::new(kit.clone()),
    ));
}

#[derive(Debug)]
struct Program {
    expressions: &'static [&'static str],
    interpreted: Arc<[OwnedGlobText]>,
}

impl PartialEq<Program> for TextGlobProgram {
    fn eq(&self, other: &Program) -> bool {
        self.compiled.patterns() == other.expressions && self.interpreted == other.interpreted
    }
}

fn check(service: &impl GlobMatchingServicePort) {
    let patterns = [GlobText("*.rs"), GlobText("a?c")];
    let retained: Arc<[OwnedGlobText]> = [OwnedGlobText {
        pattern: AuthoredGlob("a?c".into()),
        required: GlobIndex(0)..GlobIndex(1),
    }]
    .into();
    let mixed = Program {
        expressions: &[r"(?s)^.*\.rs$"],
        interpreted: retained,
    };
    let compiled = Program {
        expressions: &[r"(?s)^.*\.rs$"],
        interpreted: [].into(),
    };
    assert_eq!(service.compile_globs(patterns), mixed);
    assert_eq!(service.compile_globs([GlobText("*.rs")]), compiled);
    let expected = PredicateOutcome::Holds;
    assert_eq!(
        PredicateOutcome::from((
            &service.compile_globs(patterns),
            b"main.rs".as_slice().into()
        )),
        expected
    );
    assert_eq!(
        PredicateOutcome::from((&service.compile_globs(patterns), "aéc".as_bytes().into())),
        expected
    );
    let rejected = PredicateOutcome::Fails;
    assert_eq!(
        PredicateOutcome::from((
            &service.compile_globs(patterns),
            b"main.go".as_slice().into()
        )),
        rejected
    );
}

#[test]
fn a_prepared_interpreter_pattern_binds_without_recompilation() {
    let kit = Recorder::default();
    let patterns = crate::compare::concepts::glob_pattern::factory::new(kit.clone());
    let pattern = patterns.prepare_pattern(GlobText("a?c"));
    let program = TextGlobProgram::from(pattern);
    assert!(program.compiled.is_empty());
    assert_eq!(program.interpreted.len(), 1);
    let bound = BoundComparison::from(program);
    let worker =
        crate::compare::factory::new(crate::run_factory::native_evaluation(&kit), kit.clone());
    assert_eq!(
        worker.holds(&bound, "aéc".as_bytes().into()),
        PredicateOutcome::Holds
    );
    assert_eq!(
        worker.holds(&bound, "aééc".as_bytes().into()),
        PredicateOutcome::Fails
    );
    let snapshot = kit.snapshot().expect("pattern compilation completed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::compare::concepts::glob_pattern::service::prepare_pattern"].calls,
        1
    );
    assert!(
        !points.contains_key(
            "ryo_operators::compare::concepts::glob_matching::service::compile_globs"
        )
    );
}
