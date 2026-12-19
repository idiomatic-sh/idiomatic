//! The `validation` concept's failures.
use crate::operation_shapes::types::ArgumentSlot;
use crate::query_tokens::types::ObservationName;
use crate::query_tokens::types::OperationName;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::StepSpelling;
use crate::query_tokens::types::TypeName;
use crate::query_tokens::types::WrittenParameter;
use ryo_relations::description::types::RelationName;

/// Why a program is not valid.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ValidationError {
    /// A parameter declares an unsupported type.
    #[error("no parameter type `{}`", .kind.as_ref())]
    UnknownParameterType {
        /// Unknown type spelling.
        kind: TypeName,
        /// Location of the declaration.
        span: QuerySpan,
    },
    /// Two supplied declarations disagree about the relation that was actually requested.
    #[error("incompatible named relation {name}", name = name.as_ref())]
    IncompatibleNamed {
        /// Referenced source with disagreeing declarations.
        name: RelationName,
        /// Entire root requesting the conflicting source.
        span: QuerySpan,
    },
    /// A named output must have a stable nonblank public identity.
    #[error("an observation output name is blank")]
    BlankObservation {
        /// Span of the blank output name.
        span: QuerySpan,
    },
    /// A step validation failure attributed to its original module source.
    #[error("{error}")]
    Located {
        /// The original source and import/call trace.
        origin: QueryOrigin,
        /// The validation refusal.
        error: Box<ValidationError>,
    },
    /// A query reads a relation ryo does not own.
    #[error("no relation named `{name}`", name = name.as_ref())]
    UnknownRelation {
        /// The relation's name.
        name: RelationName,
        /// Where the query reads it.
        span: QuerySpan,
    },
    /// A query reads a step that was not defined above it.
    #[error("no step named `{name}` above this line")]
    UnknownStep {
        /// The step's name.
        name: StepSpelling,
        /// Where the query reads it.
        span: QuerySpan,
    },
    /// A query reads a parameter it did not declare.
    #[error("no parameter named `{name}`", name = .name.as_ref())]
    UnknownParameter {
        /// The parameter's name.
        name: WrittenParameter,
        /// Where the query reads it.
        span: QuerySpan,
    },
    /// A query calls an operation the language does not have.
    #[error("no operation named `{name}`", name = .name.as_ref())]
    UnknownOperation {
        /// The operation's name.
        name: OperationName,
        /// Where the query calls it.
        span: QuerySpan,
    },
    /// A call leaves out an argument its operation requires.
    #[error("`{operation}` needs the argument `{argument}`", operation=.operation.as_ref(), argument=crate::operation_shapes::constants::slot_name(*.argument))]
    MissingArgument {
        /// The operation as written.
        operation: OperationName,
        /// The argument as written.
        argument: ArgumentSlot,
        /// Where the call is.
        span: QuerySpan,
    },
    /// Two explicit exports have one public name.
    #[error("the observation `{name}` is exported twice", name = .name.as_ref())]
    DuplicateObservation {
        /// The repeated public output name.
        name: ObservationName,
        /// The second declaration.
        span: QuerySpan,
    },
    /// Two steps have one name.
    #[error("the step `{name}` is defined twice")]
    DuplicateStep {
        /// The step's name.
        name: StepSpelling,
        /// Where it is defined the second time.
        span: QuerySpan,
    },
    /// A `select` with a `join` does not say which columns it keeps.
    #[error("a select with a join must name the columns it keeps")]
    JoinNeedsColumns {
        /// Where the select is.
        span: QuerySpan,
    },
}

/// Add the source that actually owns a refusal when the linker supplied one.
pub(crate) fn attributed(error: ValidationError, origin: Option<&QueryOrigin>) -> ValidationError {
    match origin {
        Some(site) => ValidationError::Located {
            origin: site.clone(),
            error: Box::new(error),
        },
        None => error,
    }
}
