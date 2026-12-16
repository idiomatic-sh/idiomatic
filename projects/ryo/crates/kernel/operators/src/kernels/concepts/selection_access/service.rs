//! Choose a safe access path for the compiled selection.
use super::interface::SelectionAccessServicePort;
use super::types::{AccessPath, CandidateSource, PredicateAdmission};
use crate::operator_catalog::collections::operators::select::types::Candidates;
use instrumentation::Instruments;
impl From<&Candidates> for CandidateSource {
    fn from(candidates: &Candidates) -> Self {
        match candidates {
            Candidates::All => Self::Scan,
            Candidates::Literal { column, key } => Self::Literal {
                column: *column,
                key: *key,
            },
            Candidates::Member { column, keys } => Self::Member {
                column: *column,
                keys: keys.len().into(),
            },
            Candidates::Pair { left, right } => Self::Pair {
                left: *left,
                right: *right,
            },
        }
    }
}

/// Policy measured by the worker's recorder.
#[derive(Clone)]
pub(super) struct SelectionAccessService<I> {
    /// Records decisions made during binding.
    kit: I,
}

impl<I: Instruments> SelectionAccessService<I> {
    /// Use the supplied recorder for all planning decisions.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> SelectionAccessServicePort for SelectionAccessService<I> {
    fn build_selection(
        &self,
        source: CandidateSource,
        admission: PredicateAdmission,
    ) -> AccessPath {
        let kit = &self.kit;
        let point = concat!(module_path!(), stringify!(::build_selection)).into();
        let start = kit.enter(point);
        let answer = match source {
            CandidateSource::Scan => AccessPath::Scan,
            CandidateSource::Literal { .. }
            | CandidateSource::Member { .. }
            | CandidateSource::Pair { .. } => AccessPath::Probe,
        };
        let outcome = match admission {
            PredicateAdmission::Deferred => stringify!(Deferred),
            PredicateAdmission::Admitted => stringify!(Admitted),
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        answer
    }
}
