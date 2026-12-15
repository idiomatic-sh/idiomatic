//! Failures returned by the `validate` use case.
use super::constants::ANONYMOUS_SOURCE;
use super::types::{AttributedOrigin, RefusedDisplay};
use core::fmt::{Display, Formatter, Result as FmtResult};
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::{Attribution, QuerySpan, RefusalMessage, RefusedKind, RefusedQuery};

/// Why a query is not valid; each refusal has its own variant.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ValidateError {
    /// The text or its types are wrong: a check refusal, or the plan's typed checks (`PlanError::Refused`).
    #[error("{}", RefusedDisplay(error))]
    Refused {
        /// The refusal with its kind, message, span and origin.
        error: RefusedQuery,
    },
    /// A plan-only error over the whole root, or an admission fault preserving the failing step span and source.
    #[error("{}", RefusedDisplay(error))]
    Uncompilable {
        /// The refusal, made by RyoQL's `From<CheckError>` with its effective span.
        error: RefusedQuery,
    },
    /// The query compares a kind no linked language has.
    #[error("{reason}{}", AttributedOrigin::from(origin))]
    UnknownKind {
        /// The plan's message for the unknown kind: `PlanError::UnknownKind`'s Display.
        reason: RefusalMessage,
        /// Where the word is compared: `Located` or `Unlocated`.
        origin: Attribution,
        /// Named or traced comparison span, otherwise the whole root in bytes.
        span: QuerySpan,
    },
}

impl Display for RefusedDisplay<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let error = self.0;
        let origin = AttributedOrigin::from(&error.origin);
        // Syntax errors already include the byte offset. A located suffix supplies it once.
        if origin.0.is_some() && error.kind == RefusedKind::Syntax {
            Display::fmt(&error.message, f)?;
        } else {
            Display::fmt(error, f)?;
        }
        Display::fmt(&origin, f)
    }
}

impl Display for AttributedOrigin<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self.0 {
            Some(origin) => write!(
                f,
                " in query source `{}` at byte {}",
                <&str>::from(ryo_ql_syntax::query_source_id_text(&origin.source_id)),
                usize::from(origin.span.start),
            ),
            None => Ok(()),
        }
    }
}

impl<'a> From<&'a Attribution> for AttributedOrigin<'a> {
    fn from(attribution: &'a Attribution) -> Self {
        Self(match attribution {
            Attribution::Located(origin)
                if <&str>::from(ryo_ql_syntax::query_source_id_text(&origin.source_id))
                    .as_bytes()
                    != ANONYMOUS_SOURCE
                    || !ryo_ql_syntax::sites(&origin.trace).is_empty() =>
            {
                Some(origin)
            }
            Attribution::Located(_) | Attribution::Unlocated => None,
        })
    }
}
