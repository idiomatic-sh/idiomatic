//! Tests for shared grouped glob and regex pattern memoization.

use super::service::{PatternCompiler, pattern_validity, required_literal, test_pattern};
use super::types::{
    GlobLiteral, GlobPatternText, PatternKey, PatternMatch, PatternText, PatternValidity,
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
    bind_globs_calls: Arc<AtomicUsize>,
    bind_calls: Arc<AtomicUsize>,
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
    let bind_globs_calls = Arc::new(AtomicUsize::new(0_usize));
    let compare = CountingCompare {
        inner: CompareService::new(Off),
        bind_globs_calls: Arc::clone(&bind_globs_calls),
        bind_calls: Arc::new(AtomicUsize::new(0_usize)),
        barrier: None,
        refuse_all: false,
    };
    let compiler = PatternCompiler::new(compare);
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
    let barrier = Arc::new(Barrier::new(2_usize));
    let compare = CountingCompare {
        inner: CompareService::new(Off),
        bind_globs_calls: Arc::new(AtomicUsize::new(0_usize)),
        bind_calls: Arc::new(AtomicUsize::new(0_usize)),
        barrier: Some(barrier),
        refuse_all: false,
    };
    let compiler = Arc::new(PatternCompiler::new(compare));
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
        inner: CompareService::new(Off),
        bind_globs_calls: Arc::new(AtomicUsize::new(0_usize)),
        bind_calls: Arc::new(AtomicUsize::new(0_usize)),
        barrier: None,
        refuse_all: true,
    };
    let compiler = PatternCompiler::new(compare);
    let pat = compiler.compile(&PatternKey::Regex(PatternText(Box::from("[unclosed"))));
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

#[test]
fn expand_plain_glob_bytes_handles_literals_braces_and_rejects_wildcards() {
    use super::service::push_plain_glob_bytes;

    let expand = |raw: &[u8]| {
        let mut out = Vec::new();
        (push_plain_glob_bytes(TextBytes::from(raw), &mut out) == ryo_tree::Presence::Present).then(
            || {
                out.into_iter()
                    .map(|item| String::from(item.0))
                    .collect::<Vec<_>>()
            },
        )
    };
    assert_eq!(expand(b"plain_ident"), Some(vec!["plain_ident".to_owned()]));
    assert_eq!(
        expand(b"{Mutex,RwLock,RefCell}"),
        Some(vec![
            "Mutex".to_owned(),
            "RwLock".to_owned(),
            "RefCell".to_owned(),
        ])
    );
    assert_eq!(
        expand(b"pre_{a,b}_suf"),
        Some(vec!["pre_a_suf".to_owned(), "pre_b_suf".to_owned()])
    );
    assert_eq!(expand(b"{a,}"), Some(vec!["a".to_owned(), String::new()]));
    assert!(expand(b"foo*bar").is_none());
    assert!(expand(b"foo?bar").is_none());
    assert!(expand(b"foo[ab]").is_none());
    assert!(expand(b"{a,{b,c}}").is_none());
    assert!(expand(b"{a,b}{c,d}").is_none());
    assert!(expand(b"{unclosed").is_none());
    assert!(expand("{\u{03b1},\u{03b2}}".as_bytes()).is_none());
}
