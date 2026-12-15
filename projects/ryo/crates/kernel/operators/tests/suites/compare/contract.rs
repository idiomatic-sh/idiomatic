//! The selected predicate policy must reach real literal and alternative binding.
use instrumentation::Off;
use ryo_operators::{
    compare::concepts::scalar_selection::interface::ScalarSelectionServicePort,
    compare::interface::CompareServicePort, compare::types::Function,
    compare::types::FunctionItems, compare::types::PredicateOutcome,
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
    let prefix = ryo_operators::compare::factory::new(FunctionItems, Off);
    let suffix = ryo_operators::compare::factory::new(Suffix, Off);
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
