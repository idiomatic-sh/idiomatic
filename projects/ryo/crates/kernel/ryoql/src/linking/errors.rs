//! Refusals raised while linking a parsed query bundle.
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::RefusalMessage;

/// Why a parsed query bundle does not link.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LinkingError {
    /// A module-linking error located in its original source and import/call trace.
    #[error("{message}")]
    Located {
        /// The source, byte span and expansion trace that caused the refusal.
        origin: QueryOrigin,
        /// Why linking failed.
        message: RefusalMessage,
    },
}

/// Structural reason passed to the shared source-attribution boundary.
#[derive(Clone, Copy, Debug, thiserror::Error)]
pub(crate) enum LinkFault {
    /// An import alias is declared more than once.
    #[error("an import alias is declared more than once")]
    DuplicateImportAlias,
    /// Resolution does not match a written import.
    #[error("missing resolution for import")]
    MissingResolution,
    /// Extra results cannot be assigned to this source.
    #[error("unexpected import resolution")]
    ExtraResolution,
    /// Changing a validated edge could introduce an unchecked cycle.
    #[error("invocation target differs from resolved import")]
    ChangedTarget,
    /// Fragment expands to no step definitions.
    #[error("fragment expands to no step definitions")]
    EmptyFragment,
    /// The call result has no definition identity.
    #[error("the call result has no definition identity")]
    MissingCallIdentity,
    /// Fragment result has no linked identity.
    #[error("fragment result has no linked identity")]
    MissingResultIdentity,
    /// A fragment step has no definition identity.
    #[error("a fragment step has no definition identity")]
    MissingStepIdentity,
    /// A root step was passed to expansion without its definition identity.
    #[error("a root step has no definition identity")]
    MissingRootIdentity,
    /// A fresh step would reuse an identity already in scope.
    #[error("no fresh step identity is available")]
    ExhaustedStepIdentities,
    /// The returned step is not declared in this fragment.
    #[error("the returned step is not declared in this fragment")]
    UndeclaredReturnedStep,
    /// This filter position requires a text or number parameter.
    #[error("this filter position requires a text or number parameter")]
    InvalidFilterParameter,
}
