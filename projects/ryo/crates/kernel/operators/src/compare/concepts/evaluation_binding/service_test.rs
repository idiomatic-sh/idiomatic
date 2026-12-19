//! Check the selected binder and evaluator against independently known literal answers.
use super::interface::EvaluationBindingServicePort;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort as _;
use crate::compare::concepts::glob_pattern::types::GlobText;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort as _;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::concepts::scalar_worker::interface::ScalarWorkerServicePort;
use crate::compare::schema::FileDecision;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{BoundComparison, Function, PredicateOutcome, Scalar};
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::FileDomain;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_match::interface::ScalarMatchServicePort as _;
use crate::scalar_selection::interface::ScalarSelectionServicePort as _;
use crate::scalar_selection::service_test::Remap;
use crate::test_worker::Context;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::types::CellKind;
use std::cell::Cell;
use std::collections::BTreeMap;

/// Count actual file loans, independently of the binding worker's recorder.
#[derive(Clone)]
struct Traced<'a, S>(&'a Cell<usize>, &'a S);

impl<S: ScalarWorkerServicePort> ObservationServicePort for Traced<'_, S> {
    type Kit = S::Kit;
    fn operation_observer(&self) -> &Self::Kit {
        self.1.operation_observer()
    }
}
impl<S: ScalarWorkerServicePort> ScalarBindingsServicePort for Traced<'_, S> {
    type Selection = S::Selection;
    fn selected_functions(&self) -> &Self::Selection {
        self.1.selected_functions()
    }
}
impl<S: ScalarWorkerServicePort> ScalarWorkerServicePort for Traced<'_, S> {
    type Session<'a, B, W>
        = S::Session<'a, B, W>
    where
        Self: 'a,
        B: ExpressionBindingServicePort + 'a,
        W: ScalarWordsServicePort + 'a;
    type Policy<'a>
        = S::Policy<'a>
    where
        Self: 'a;
    fn scalar_policy(&self) -> Self::Policy<'_> {
        self.0.set(self.0.get() + 1);
        self.1.scalar_policy()
    }
}

#[test]
fn active_evaluation_binds_globs_and_uses_the_installed_recorder() {
    const COMPILE: &str = "ryo_operators::compare::concepts::glob_matching::service::compile_globs";
    const MATCHED: &str = "ryo_operators::compare::concepts::scalar_evaluation::service::matched";
    const OPEN: &str = "ryo_operators::compare::concepts::evaluation_binding::service::evaluation";
    let kit = Recorder::default();
    let compiler = Recorder::default();
    let binding = Recorder::default();
    let loans = Cell::new(0);
    let scalar = crate::compare::concepts::scalar_evaluation::factory::new(
        ScanRecorder {
            scope: "scalar",
            events: kit.clone(),
        },
        Remap(Function::StartsWith, Function::EndsWith),
    );
    let worker = super::factory::new(
        Traced(&loans, &scalar),
        crate::run_factory::globs(&ScanRecorder {
            scope: "globs",
            events: compiler.clone(),
        }),
        ScanRecorder {
            scope: "binding",
            events: binding.clone(),
        },
    );
    check(&worker, Function::EndsWith);
    assert_eq!(loans.get(), 4);
    assert_eq!(compiler, Calls(COMPILE, 3));
    assert_eq!(compiler, Calls(OPEN, 0));
    assert_eq!(compiler, Calls(MATCHED, 0));
    assert_eq!(binding, Calls(OPEN, 4));
    assert_eq!(binding, Calls(MATCHED, 0));
    assert_eq!(binding, Calls(COMPILE, 0));
    assert_eq!(kit, Calls(OPEN, 0));
    // The explicit glob match contributes one call. Each file_rejection checks
    // one StartsWith predicate, once for the passing file and once for the refusal.
    assert_eq!(kit, Calls(MATCHED, 3));
    assert_eq!(kit, Calls(COMPILE, 0));
    assert_eq!(binding, Calls("operators.compare.bind.ends_with", 3));
    assert_eq!(binding, Calls("operators.compare.bind.starts_with", 0));
    assert_eq!(kit, Calls("operators.compare.bind.ends_with", 0));
    let fresh = Recorder::default();
    check(
        &super::factory::new(
            crate::compare::concepts::scalar_evaluation::factory::new(
                ScanRecorder {
                    scope: "scalar",
                    events: fresh.clone(),
                },
                Remap(Function::StartsWith, Function::StartsWith),
            ),
            crate::run_factory::globs(&fresh),
            ScanRecorder {
                scope: "binding",
                events: fresh.clone(),
            },
        ),
        Function::StartsWith,
    );
    assert_eq!(fresh, Calls("operators.compare.bind.starts_with", 3));
    assert_eq!(fresh, Calls("operators.compare.bind.ends_with", 0));
}
fn check(
    service: &(
         impl EvaluationBindingServicePort
         + ExpressionBindingServicePort
         + GlobCompilerServicePort
         + ScalarBindingsServicePort<Selection = Remap>
         + ObservationServicePort<Kit = ScanRecorder>
     ),
    selected: Function,
) {
    assert_eq!(service.operation_observer().scope, "binding");
    assert_eq!(
        service.selected_functions(),
        &Remap(Function::StartsWith, selected)
    );
    assert_eq!(
        service.selected_functions().select(Function::GlobAny),
        Function::GlobAny
    );
    assert_eq!(
        &service.operation_observer().events,
        &Calls("operators.compare.bind.glob_any", 0)
    );
    let matching = b"django/input.py".as_slice().into();
    let other = b"other.py".as_slice().into();
    let nested = service
        .glob_compiler()
        .compile_globs([GlobText("django/*")]);
    let top = service.glob_compiler().compile_globs([GlobText("other.*")]);
    assert_eq!(
        (
            PredicateOutcome::from((&nested, matching)),
            PredicateOutcome::from((&nested, other))
        ),
        (PredicateOutcome::Holds, PredicateOutcome::Fails)
    );
    assert_eq!(
        (
            PredicateOutcome::from((&top, matching)),
            PredicateOutcome::from((&top, other))
        ),
        (PredicateOutcome::Fails, PredicateOutcome::Holds)
    );
    let bound = service
        .bind_expression(Function::GlobAny, b"django/*".as_slice().into())
        .expect("bound glob");
    assert_eq!(
        service.evaluate_bound(&bound, matching),
        PredicateOutcome::Holds
    );
    assert_eq!(
        service.evaluate_bound(&bound, other),
        PredicateOutcome::Fails
    );
    assert_eq!(
        service
            .bind_expression(Function::StartsWith, matching)
            .map(|value| Function::from(&value)),
        Ok(selected)
    );
    // The installed prefix remapping leaves ordinary regex binding unchanged.
    assert_eq!(
        service
            .bind_expression(Function::Matches, b"^django/".as_slice().into())
            .map(|value| Function::from(&value)),
        Ok(Function::Matches)
    );
    assert_eq!(
        service
            .bind_expression(Function::Concat, other)
            .map(|value| Function::from(&value)),
        Err(OperatorFault::WrongTest)
    );

    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let prefix = dictionaries.intern(&mut dictionary, b"django/".as_slice().into());
    let suffix = dictionaries.intern(&mut dictionary, b".py".as_slice().into());
    let (pass, reject) = file_predicates(selected, prefix, suffix);
    let mut words = Context {
        dictionaries,
        dictionary,
        rendered: BTreeMap::new(),
        bytes: Vec::new(),
    };
    let value = Scalar::Value(CellKind::Number, 7.into());
    assert_eq!(
        service.evaluation()(&mut words).evaluate_file(&value, 1.into()),
        Ok(ScalarCell(CellKind::Number, 7.into()))
    );
    let invalid = Scalar::Call(Function::StartsWith, vec![]);
    assert_eq!(
        service.evaluation()(&mut words).evaluate_file(&invalid, 1.into()),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(
        service.evaluation()(&mut words).evaluate_file(&value, 1.into()),
        Ok(ScalarCell(CellKind::Number, 7.into()))
    );
    check_file(service, &mut words, &bound, &pass, &reject);
    assert_eq!(
        &service.operation_observer().events,
        &Calls("operators.compare.bind.glob_any", 1)
    );
}

fn check_file(
    service: &impl EvaluationBindingServicePort,
    words: &mut impl ScalarWordsServicePort,
    bound: &BoundComparison,
    pass: &Scalar,
    reject: &Scalar,
) {
    let mut evaluator = service.evaluation()(words);
    assert_eq!(
        evaluator.matched(CellKind::File, 1.into(), bound),
        PredicateOutcome::Holds
    );
    assert_eq!(
        evaluator.file_rejection(pass, 1.into(), FileDomain::SingleFileClean),
        FileDecision::Proceed
    );
    assert_eq!(
        evaluator.file_rejection(reject, 1.into(), FileDomain::SingleFileClean),
        FileDecision::Rejected(reject)
    );
}

/// The active path is django/input.py. Each spelling fits only one end.
fn file_predicates(selected: Function, prefix: TextId, suffix: TextId) -> (Scalar, Scalar) {
    let predicate = |word: TextId| {
        Scalar::Call(
            Function::StartsWith,
            vec![
                Scalar::Column(0.into(), 0.into(), CellKind::File),
                Scalar::Value(CellKind::Symbol, u64::from(u32::from(word)).into()),
            ],
        )
    };
    if selected == Function::EndsWith {
        (predicate(suffix), predicate(prefix))
    } else {
        (predicate(prefix), predicate(suffix))
    }
}
