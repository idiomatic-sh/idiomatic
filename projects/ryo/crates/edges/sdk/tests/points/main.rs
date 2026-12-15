//! Integration proof that `idiomatic-sh-ryo-sdk` enters and strictly balances both SDK measuring
//! points (`sdk.linter.new`, `sdk.linter.lint`) with exact `rows_in`/`rows_out` counts and enters
//! zero lint points on an empty batch.

use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo::query::{
    CacheAdapter, ClosedInventory, Corpus, CorpusListing, GivenProjectInventory,
    LanguageRegistrations, Linter, ProjectAuthorityInputs, ProjectSearchScope, QueryRequest,
    ReportAdapter, RepositorySource, SourceLanguage, WorkerPool,
};
use std::collections::BTreeMap;
use std::fs;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, ThreadId};

/// Recorded span event with optional leave counts.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RecordedSpan {
    /// Point name.
    point: String,
    /// `(count_name, value)` pairs supplied at `leave`.
    counts: Vec<(String, u64)>,
}

/// Thread-safe LIFO balance checker for all entered and left instrumentation points.
#[derive(Default)]
struct LifoState {
    /// Per-thread active span stacks.
    stacks: Vec<(ThreadId, Vec<PointName>)>,
    /// Completed spans in leave order.
    completed: Vec<RecordedSpan>,
}

/// Recording measurement kit enforcing strict per-thread LIFO enter/leave nesting.
#[derive(Clone, Default)]
struct LifoInstruments(Arc<Mutex<LifoState>>);

impl LifoInstruments {
    /// Returns completed spans and asserts no unclosed spans remain on any thread.
    fn finish(&self) -> Vec<RecordedSpan> {
        let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for (tid, stack) in &guard.stacks {
            assert!(
                stack.is_empty(),
                "unclosed instrumentation spans on thread {tid:?}: {stack:?}"
            );
        }
        guard.completed.clone()
    }
}

impl Instruments for LifoInstruments {
    type Start = (ThreadId, PointName);

    fn enter(&self, point: PointName) -> Self::Start {
        let tid = thread::current().id();
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, stack)) = guard.stacks.iter_mut().find(|(id, _)| *id == tid) {
            stack.push(point);
        } else {
            guard.stacks.push((tid, vec![point]));
        }
        (tid, point)
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let (expected_tid, point) = start;
        let current_tid = thread::current().id();
        assert_eq!(
            current_tid,
            expected_tid,
            "point {} left on wrong thread",
            <&str>::from(point)
        );
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let popped = guard
            .stacks
            .iter_mut()
            .find(|(id, _)| *id == current_tid)
            .and_then(|(_, stack)| stack.pop());
        assert_eq!(
            popped,
            Some(point),
            "LIFO mismatch leaving {}",
            <&str>::from(point)
        );
        let pairs: Vec<(String, u64)> = counts
            .iter()
            .map(|entry| {
                (
                    String::from(<&str>::from(entry.name)),
                    u64::from(entry.value),
                )
            })
            .collect();
        guard.completed.push(RecordedSpan {
            point: String::from(<&str>::from(point)),
            counts: pairs,
        });
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

#[test]
fn sdk_enters_and_balances_linter_new_and_linter_lint_points() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("hello.txt"), "hello").expect("write file");

    let kit = LifoInstruments::default();
    let linter = Linter::instrumented(
        LanguageRegistrations::instrumented(kit.clone()),
        WorkerPool::current_thread(kit.clone()),
        CacheAdapter::off(),
        ReportAdapter::off(),
    );

    // Empty batch must return immediately and enter zero `sdk.linter.lint` points.
    assert_eq!(linter.lint(Vec::new()).len(), 0_usize);
    let after_empty = kit.finish();
    assert_eq!(
        after_empty
            .iter()
            .filter(|span| span.point == "sdk.linter.new")
            .count(),
        1_usize
    );
    assert_eq!(
        after_empty
            .iter()
            .filter(|span| span.point == "sdk.linter.lint")
            .count(),
        0_usize
    );

    // Non-empty batch must enter `sdk.linter.lint` once with `rows_in=1` and `rows_out=1`.
    let request = QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: dir.path().to_path_buf(),
        project_search_scope: ProjectSearchScope::default(),
        rules: BTreeMap::new(),
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Walked),
        beside: Vec::new(),
    };
    let answers = linter.lint(vec![request]);
    assert_eq!(answers.len(), 1_usize);
    let _report = answers[0].as_ref().expect("lint succeeds");

    let after_run = kit.finish();
    let lint_spans: Vec<&RecordedSpan> = after_run
        .iter()
        .filter(|span| span.point == "sdk.linter.lint")
        .collect();
    assert_eq!(lint_spans.len(), 1_usize);
    assert_eq!(
        lint_spans[0].counts,
        vec![
            (String::from("rows_in"), 1_u64),
            (String::from("rows_out"), 1_u64),
        ]
    );
}
