//! Public `Validator` handle for `query validate`.

use core::fmt;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;

/// Composed RyoQL query validator wired once at construction and safe to share across threads.
///
/// ```
/// use ryo::query::{LanguageRegistrations, QueryText, RyoQlQuery, ValidateRequest, Validator};
///
/// let validator = Validator::new(LanguageRegistrations::default());
/// let query = RyoQlQuery::try_from(QueryText::from(String::from(
///     "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");",
/// )))
/// .expect("valid RyoQL");
/// let report = validator
///     .validate(ValidateRequest {
///         text: query,
///         hosted: Vec::new(),
///         observations: Vec::new(),
///         named: Vec::new(),
///     })
///     .expect("query validates");
/// assert!(u64::from(report.steps) >= 1);
/// ```
pub struct Validator {
    /// Composed validation use case built once in `new` or `instrumented`.
    // ignore: idiomatic.arch/no-dyn-trait - erases caller's Instruments choice behind non-generic Validator
    pub(super) inner: Box<dyn ValidateUseCase>,
}

impl fmt::Debug for Validator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(Validator))
            .finish_non_exhaustive()
    }
}

/// Attach SDK timing before type erasure without another box or virtual call.
pub(super) struct MeasuredValidation<V, I> {
    /// Composed validation pipeline.
    pub(super) inner: V,
    /// Instrumentation selected by the SDK caller.
    pub(super) instruments: I,
}

/// Measurement vocabulary for the SDK validator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ValidationPoint {
    /// One checked request forwarded to the workflow.
    Dispatch,
}

impl From<ValidationPoint> for instrumentation::PointName {
    fn from(point: ValidationPoint) -> Self {
        match point {
            ValidationPoint::Dispatch => {
                const { instrumentation::point_literal(super::constants::DISPATCH) }
            }
        }
    }
}
