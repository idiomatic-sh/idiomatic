//! The selected predicate policy must reach real literal and alternative binding.
use instrumentation::Off;
use ryo_operators::compare::concepts::{
    glob_matching,
    glob_matching::interface::GlobMatchingServicePort,
    glob_pattern,
    glob_pattern::interface::GlobPatternServicePort,
    glob_pattern::types::{GlobText, OwnedGlobText, TextGlobProgram},
};
use ryo_operators::scalar_selection;
use ryo_operators::{
    compare::interface::CompareServicePort, compare::types::Function,
    compare::types::PredicateOutcome, scalar_selection::interface::ScalarSelectionServicePort,
};

/// Use the suffix implementation when an authored query asks for a prefix.
#[derive(Clone)]
struct Suffix;
impl ScalarSelectionServicePort for Suffix {
    fn select(&self, function: Function) -> Function {
        if function == Function::StartsWith {
            Function::EndsWith
        } else {
            function
        }
    }
}

#[test]
fn independent_workers_keep_their_selection_across_failed_binding() {
    let prefix = ryo_operators::compare::factory::new(
        crate::run_factory::evaluation(scalar_selection::factory::new(Off), &Off),
        Off,
    );
    let suffix =
        ryo_operators::compare::factory::new(crate::run_factory::evaluation(Suffix, &Off), Off);
    check(&prefix, PredicateOutcome::Holds, PredicateOutcome::Fails);
    check(&suffix, PredicateOutcome::Fails, PredicateOutcome::Holds);
    check(&prefix, PredicateOutcome::Holds, PredicateOutcome::Fails);
}

fn check(service: &impl CompareServicePort, first: PredicateOutcome, last: PredicateOutcome) {
    let predicate = service
        .bind(Function::StartsWith, b"ab".as_slice().into())
        .expect("valid affix");
    assert!(matches!(
        service.bind(Function::Matches, b"[".as_slice().into()),
        Err(ryo_operators::operator_catalog::errors::OperatorFault::InvalidPattern(_))
    ));
    assert_eq!(service.holds(&predicate, b"abc".as_slice().into()), first);
    assert_eq!(service.holds(&predicate, b"cab".as_slice().into()), last);
    let rebound = service
        .bind(Function::StartsWith, b"cd".as_slice().into())
        .expect("rebind the selected affix after the refused pattern");
    assert_eq!(service.holds(&rebound, b"cde".as_slice().into()), first);
    assert_eq!(service.holds(&rebound, b"ecd".as_slice().into()), last);
    let globs = service
        .bind_globs(&["src/*.rs".to_owned().into(), "case[1-3]".to_owned().into()])
        .expect("valid alternatives");
    assert_eq!(
        service.holds(&globs, b"src/file.rs".as_slice().into()),
        PredicateOutcome::Holds
    );
    assert_eq!(
        service.holds(&globs, b"case1".as_slice().into()),
        PredicateOutcome::Holds
    );
    assert_eq!(
        service.holds(&globs, b"case4".as_slice().into()),
        PredicateOutcome::Fails
    );
}

/// Resolve the project alias before compiling the remaining alternatives.
#[derive(Clone)]
struct Aliases<M>(M);

impl<M: GlobMatchingServicePort> GlobMatchingServicePort for Aliases<M> {
    fn compile_globs<'a>(
        &self,
        patterns: impl IntoIterator<Item = GlobText<'a>>,
    ) -> TextGlobProgram {
        self.0
            .compile_globs(patterns.into_iter().map(|pattern| match pattern.0 {
                "project" => GlobText("src/?"),
                _ => pattern,
            }))
    }
}

/// Use a fixture-specific interpretation of a single-character path.
#[derive(Clone)]
struct Paths<P>(P);

impl<P: GlobPatternServicePort> GlobPatternServicePort for Paths<P> {
    fn prepare_pattern(&self, pattern: GlobText<'_>) -> OwnedGlobText {
        self.0.prepare_pattern(match pattern.0 {
            "src/?" => GlobText("src/[ab]"),
            _ => pattern,
        })
    }
}

#[test]
fn single_and_list_bindings_use_both_selected_glob_services() {
    let paths = Paths(glob_pattern::factory::new(Off));
    let aliases = Aliases(glob_matching::factory::new(Off, paths));
    let worker = ryo_operators::compare::factory::new(
        ryo_operators::compare::concepts::evaluation_binding::factory::new(
            ryo_operators::compare::concepts::scalar_evaluation::factory::new(
                Off,
                scalar_selection::factory::new(Off),
            ),
            aliases,
            Off,
        ),
        Off,
    );
    let single = worker
        .bind(Function::GlobAny, b"project".as_slice().into())
        .expect("alias");
    let list = worker
        .clone()
        .bind_globs(&["project".to_owned().into(), "tests/*".to_owned().into()])
        .expect("alternatives");
    for bound in [&single, &list] {
        assert_eq!(
            worker.holds(bound, b"src/a".as_slice().into()),
            PredicateOutcome::Holds
        );
        assert_eq!(
            worker.holds(bound, b"src/c".as_slice().into()),
            PredicateOutcome::Fails
        );
        assert_eq!(
            worker.holds(bound, b"project".as_slice().into()),
            PredicateOutcome::Fails
        );
    }
    assert_eq!(
        worker.holds(&list, b"tests/example".as_slice().into()),
        PredicateOutcome::Holds
    );
    assert_eq!(
        worker.holds(&single, b"tests/example".as_slice().into()),
        PredicateOutcome::Fails
    );
}
