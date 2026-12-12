//! The `check` port adapter forwarding to `ryo_ryoql::Check`.

use crate::outbound::check::interface::CheckPort;
use crate::outbound::check::types::CheckPoint;
use instrumentation::Instruments;
use ryo_ryoql::{
    Attribution, Check, CheckError, CheckedQuery, QueryRequest, QuerySummary, QueryView,
};

/// Pass-through adapter bridging `ryo_ryoql::Check` to [`CheckPort`].
///
/// The `validate.validate.{check,locate,summary}` measuring points are emitted by
/// `ValidateUseCaseImpl` so every injected `CheckPort` implementation records them once.
#[derive(Debug)]
pub(crate) struct CheckRyoqlAdapter<C, I> {
    /// Underlying RyoQL front-check service.
    check: C,
    /// Worker measurements for calls into the concrete service.
    instruments: I,
}

impl<C, I> CheckRyoqlAdapter<C, I> {
    /// Wraps a RyoQL `Check` collaborator and its measurement kit.
    #[must_use = "use the constructed check adapter as a CheckPort"]
    pub(crate) const fn new(check: C, kit: I) -> Self {
        Self {
            check,
            instruments: kit,
        }
    }
}

impl<C: Check, I: Instruments> CheckPort for CheckRyoqlAdapter<C, I> {
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        self.instruments
            .measure(CheckPoint::Ryoql.into(), || self.check.check(request))
    }

    fn summary(&self, checked: &CheckedQuery) -> QuerySummary {
        self.check.summary(checked)
    }

    fn locate(&self, checked: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        self.check.locate(checked, word)
    }
}
