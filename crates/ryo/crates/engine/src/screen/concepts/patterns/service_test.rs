//! Tests for shared grouped glob and regex pattern memoization.

use super::service::{compile_pattern, pattern_validity, required_literal, test_pattern};
use super::types::{
    GlobLiteral, GlobPatternText, PatternKey, PatternMatch, PatternMemo, PatternText,
    PatternValidity,
};
use instrumentation::Off;
use ryo_operators::{
    BoundComparison, Compare, CompareService, Function, LiteralText, OperatorFault,
};
use ryo_symbols::TextBytes;
use std::sync::{
    Arc, Barrier,
    atomic::{AtomicUsize, Ordering},
};

/// Counting `Compare` double verifying single-bind semantics and concurrent initialization.
struct CountingCompare {
    inner: CompareService<Off>,
    bind_globs_calls: AtomicUsize,
    bind_calls: AtomicUsize,
    barrier: Option<Arc<Barrier>>,
    refuse_all: bool,
}

impl Compare for CountingCompare {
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
        required_literal(GlobPatternText("*_service.ext")),
        Some(GlobLiteral("_service.ext")),
        "brace-free glob must extract its longest literal run"
    );
    assert_eq!(
        required_literal(GlobPatternText("{alpha,beta}*.ext")),
        None,
        "braced alternation must decline literal gate extraction"
    );
    assert_eq!(
        required_literal(GlobPatternText("src/**/demo.ext")),
        None,
        "globstar must decline literal gate extraction"
    );
}

#[test]
fn a_grouped_pattern_binds_once() {
    let memo = Arc::new(PatternMemo::default());
    let compare = CountingCompare {
        inner: CompareService::new(Off),
        bind_globs_calls: AtomicUsize::new(0_usize),
        bind_calls: AtomicUsize::new(0_usize),
        barrier: None,
        refuse_all: false,
    };
    let key = PatternKey::Globs(
        vec![
            LiteralText::from(String::from("*_alpha.ext")),
            LiteralText::from(String::from("*_beta.ext")),
        ]
        .into(),
    );
    let first = compile_pattern(&memo, &key, &compare);
    let second = compile_pattern(&memo, &key, &compare);
    assert_eq!(
        compare.bind_globs_calls.load(Ordering::SeqCst),
        1_usize,
        "distinct ordered glob list must bind exactly once across calls"
    );
    assert_eq!(
        test_pattern(&first, TextBytes::from(b"demo_alpha.ext".as_slice())),
        PatternMatch::Matches,
        "matching candidate must pass literal gate and bound glob comparison"
    );
    assert_eq!(
        test_pattern(&second, TextBytes::from(b"demo_gamma.ext".as_slice())),
        PatternMatch::Misses,
        "non-matching candidate must be rejected"
    );
}

#[test]
fn distinct_keys_initialize_concurrently_outside_memo_lock() {
    let memo = Arc::new(PatternMemo::default());
    let barrier = Arc::new(Barrier::new(2_usize));
    let compare = Arc::new(CountingCompare {
        inner: CompareService::new(Off),
        bind_globs_calls: AtomicUsize::new(0_usize),
        bind_calls: AtomicUsize::new(0_usize),
        barrier: Some(barrier),
        refuse_all: false,
    });
    let memo_a = Arc::clone(&memo);
    let cmp_a = Arc::clone(&compare);
    let thread_a = std::thread::spawn(move || {
        compile_pattern(
            &memo_a,
            &PatternKey::Regex(PatternText(Box::from("alpha_[0-9]+"))),
            cmp_a.as_ref(),
        )
    });
    let memo_b = Arc::clone(&memo);
    let cmp_b = Arc::clone(&compare);
    let thread_b = std::thread::spawn(move || {
        compile_pattern(
            &memo_b,
            &PatternKey::Regex(PatternText(Box::from("beta_[0-9]+"))),
            cmp_b.as_ref(),
        )
    });
    let first_done = thread_a.join().is_ok();
    let second_done = thread_b.join().is_ok();
    assert!(
        first_done && second_done,
        "distinct keys must compile concurrently without deadlocking on the memo lock"
    );
}

#[test]
fn refused_bind_preserves_unknown_polarity_and_marks_refused() {
    let memo = PatternMemo::default();
    let compare = CountingCompare {
        inner: CompareService::new(Off),
        bind_globs_calls: AtomicUsize::new(0_usize),
        bind_calls: AtomicUsize::new(0_usize),
        barrier: None,
        refuse_all: true,
    };
    let pat = compile_pattern(
        &memo,
        &PatternKey::Regex(PatternText(Box::from("[unclosed"))),
        &compare,
    );
    assert_eq!(
        pattern_validity(&pat),
        PatternValidity::Refused,
        "refused pattern must report PatternValidity::Refused"
    );
    assert_eq!(
        test_pattern(&pat, TextBytes::from(b"anything".as_slice())),
        PatternMatch::Unknown,
        "refused pattern must return Unknown so either polarity remains possible"
    );
}
