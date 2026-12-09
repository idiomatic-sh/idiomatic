//! The `check` port adapter forwarding to `ryo_ryoql::Check` with injected instrumentation.

use super::types::CheckPoint;
use crate::outbound::check::interface::CheckPort;
use instrumentation::{Instruments, PointName};
use ryo_ryoql::{
    Attribution, Check, CheckError, CheckedQuery, QueryRequest, QuerySummary, QueryView,
};

/// Metered adapter bridging `ryo_ryoql::Check` to [`CheckPort`].
#[derive(Debug)]
pub(crate) struct CheckRyoqlAdapter<C, I> {
    /// Underlying RyoQL front-check service.
    check: C,
    /// Injected measurement kit.
    kit: I,
}

impl<C, I> CheckRyoqlAdapter<C, I> {
    /// Wraps a RyoQL `Check` collaborator and its measurement kit.
    #[must_use = "use the constructed check adapter as a CheckPort"]
    pub(crate) const fn new(check: C, kit: I) -> Self {
        Self { check, kit }
    }
}

impl<C: Check, I: Instruments> CheckPort for CheckRyoqlAdapter<C, I> {
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        let start = self.kit.enter(PointName::from(CheckPoint::Check));
        let answer = self.check.check(request);
        self.kit.leave(start, &[]);
        answer
    }

    fn summary(&self, checked: &CheckedQuery) -> QuerySummary {
        let start = self.kit.enter(PointName::from(CheckPoint::Summary));
        let answer = self.check.summary(checked);
        self.kit.leave(start, &[]);
        answer
    }

    fn locate(&self, checked: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        let start = self.kit.enter(PointName::from(CheckPoint::Locate));
        let answer = self.check.locate(checked, word);
        self.kit.leave(start, &[]);
        answer
    }
}
