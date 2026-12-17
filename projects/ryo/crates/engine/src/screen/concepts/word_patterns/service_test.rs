//! Tests for shared grouped glob and regex pattern memoization.
use super::interface::WordPatternsServicePort;
use crate::scan::service_test as wiring;
use ryo_operators::compare::types::PredicateOutcome;

use super::types::{
    GlobLiteral, GlobPatternText, PatternKey, PatternMatch, PatternText, PatternValidity,
};
use instrumentation::Off;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::compare::types::BoundComparison;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_symbols::lookup::types::TextBytes;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};

/// Counting `CompareServicePort` double verifying single-bind semantics and concurrent initialization.
struct CountingCompare<C> {
    inner: C,
    bind_globs_calls: Arc<AtomicUsize>,
    bind_calls: Arc<AtomicUsize>,
    barrier: Option<Arc<Barrier>>,
    refuse_all: bool,
}

impl<C: CompareServicePort> CompareServicePort for CountingCompare<C> {
    fn holds(&self, comparison: &BoundComparison, text: TextBytes<'_>) -> PredicateOutcome {
        self.inner.holds(comparison, text)
    }
    fn bind(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        let _prev = self.bind_calls.fetch_add(1_usize, Ordering::SeqCst);
        if let Some(gate) = &self.barrier {
            let _wait = gate.wait();
        }
        if self.refuse_all {
            return self
                .inner
                .bind(Function::Matches, TextBytes::from(b"[".as_slice()));
        }
        self.inner.bind(function, right)
    }

    fn bind_globs(&self, patterns: &[LiteralText]) -> Result<BoundComparison, OperatorFault> {
        let _prev = self.bind_globs_calls.fetch_add(1_usize, Ordering::SeqCst);
        if let Some(gate) = &self.barrier {
            let _wait = gate.wait();
        }
        if self.refuse_all {
            return self
                .inner
                .bind(Function::Matches, TextBytes::from(b"[".as_slice()));
        }
        self.inner.bind_globs(patterns)
    }
}

#[test]
fn required_literal_handles_brace_free_and_complex_globs() {
    assert_eq!(
        Option::<GlobLiteral<'_>>::from(GlobPatternText("*_service.ext")),
        Some(GlobLiteral("_service.ext")),
        "brace-free glob must extract its longest literal run"
    );
    assert_eq!(
        Option::<GlobLiteral<'_>>::from(GlobPatternText("{alpha,beta}*.ext")),
        None,
        "braced alternation must decline literal gate extraction"
    );
    assert_eq!(
        Option::<GlobLiteral<'_>>::from(GlobPatternText("src/**/demo.ext")),
        None,
        "globstar must decline literal gate extraction"
    );
}

#[test]
fn a_grouped_pattern_binds_once() {
    let bind_globs_calls = Arc::new(AtomicUsize::new(0_usize));
    let compare = CountingCompare {
        inner: wiring::compare(Off),
        bind_globs_calls: Arc::clone(&bind_globs_calls),
        bind_calls: Arc::new(AtomicUsize::new(0_usize)),
        barrier: None,
        refuse_all: false,
    };
    let compiler = super::factory::new(compare, Off);
    let key = PatternKey::Globs(
        vec![
            LiteralText::from(String::from("*_alpha.ext")),
            LiteralText::from(String::from("*_beta.ext")),
        ]
        .into(),
    );
    let first = compiler.compile(&key);
    let second = compiler.compile(&key);
    assert_eq!(
        bind_globs_calls.load(Ordering::SeqCst),
        1_usize,
        "distinct ordered glob list must bind exactly once across calls"
    );
    assert_eq!(
        compiler.test_pattern(&first, TextBytes::from(b"demo_alpha.ext".as_slice())),
        PatternMatch::Matches,
        "matching candidate must pass literal gate and bound glob comparison"
    );
    assert_eq!(
        compiler.test_pattern(&second, TextBytes::from(b"demo_gamma.ext".as_slice())),
        PatternMatch::Misses,
        "non-matching candidate must be rejected"
    );
}

#[test]
fn distinct_keys_initialize_concurrently_outside_memo_lock() {
    let barrier = Arc::new(Barrier::new(2_usize));
    let compare = CountingCompare {
        inner: wiring::compare(Off),
        bind_globs_calls: Arc::new(AtomicUsize::new(0_usize)),
        bind_calls: Arc::new(AtomicUsize::new(0_usize)),
        barrier: Some(barrier),
        refuse_all: false,
    };
    let compiler = Arc::new(super::factory::new(compare, Off));
    let cmp_a = Arc::clone(&compiler);
    let thread_a = std::thread::spawn(move || {
        cmp_a.compile(&PatternKey::Regex(PatternText(Box::from("alpha_[0-9]+"))))
    });
    let cmp_b = Arc::clone(&compiler);
    let thread_b = std::thread::spawn(move || {
        cmp_b.compile(&PatternKey::Regex(PatternText(Box::from("beta_[0-9]+"))))
    });
    let first_done = thread_a
        .join()
        .expect("thread_a must complete without deadlocking on the memo lock");
    let second_done = thread_b
        .join()
        .expect("thread_b must complete without deadlocking on the memo lock");
    assert!(
        matches!(first_done.outcome, super::types::CompiledOutcome::Ready(_))
            && matches!(second_done.outcome, super::types::CompiledOutcome::Ready(_)),
        "distinct keys must compile concurrently without deadlocking on the memo lock"
    );
}

#[test]
fn refused_bind_preserves_unknown_polarity_and_marks_refused() {
    let compare = CountingCompare {
        inner: wiring::compare(Off),
        bind_globs_calls: Arc::new(AtomicUsize::new(0_usize)),
        bind_calls: Arc::new(AtomicUsize::new(0_usize)),
        barrier: None,
        refuse_all: true,
    };
    check(&super::factory::new(compare, Off));
}
fn check(service: &impl WordPatternsServicePort) {
    let valid = PatternKey::Regex(PatternText(Box::from("valid")));
    assert_eq!(
        PatternValidity::from(&service.compile(&valid)),
        PatternValidity::Refused
    );
    let pat = service.compile(&PatternKey::Regex(PatternText(Box::from("[unclosed"))));
    assert_eq!(
        PatternValidity::from(&pat),
        PatternValidity::Refused,
        "refused pattern must report PatternValidity::Refused"
    );
    assert_eq!(
        service.test_pattern(&pat, TextBytes::from(b"anything".as_slice())),
        PatternMatch::Unknown,
        "refused pattern must return Unknown so either polarity remains possible"
    );
}
