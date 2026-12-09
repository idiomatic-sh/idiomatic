//! Front checks composed with the caller's syntax, relation catalog, operator catalog and instruments.
use super::{
    errors::CheckError,
    interface::Check,
    types::{
        CheckedQuery, ObservationBindingName, ObservationName, PlanParameter, QueryRequest,
        QuerySummary,
    },
};
use crate::expanding::service::link_with_observations;
use crate::observation_inputs::service::validate_inputs;
use crate::operation_shapes::constants::parameter_kind_named;
use crate::operation_shapes::service::{operators_used, relations_read};

use crate::parse::types::{ParsedModules, RyoqlPoint};
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::{QuerySpan, QueryView};
use crate::syntax::errors::SyntaxError;
use crate::syntax::interface::Syntax;
use crate::validation::errors::ValidationError;
use crate::validation::service::validate_with_observations;
use instrumentation::{Instruments, PointName};
use ryo_operators::{OperatorCatalog, OperatorWord};
use ryo_relations::{Catalog, RelationLookup, RelationName};

/// The concrete services supplied by the construction edge.
pub trait CheckEnv: Send + Sync {
    /// Source reader.
    type Syntax: Syntax;
    /// Relation descriptors.
    type Catalog: Catalog + Send + Sync;
    /// Operator descriptors.
    type Operators: OperatorCatalog + Send + Sync;
    /// Instruments covering this check.
    type Instruments: Instruments;
}
/// Checks a request with collaborators retained at construction.
#[derive(Debug)]
pub struct CheckService<E: CheckEnv> {
    /// Reader supplied at composition.
    syntax: E::Syntax,
    /// Declared relation vocabulary.
    catalog: E::Catalog,
    /// Operator vocabulary and argument roles.
    operators: E::Operators,
    /// Recorder supplied when constructing this service.
    instruments: E::Instruments,
}
impl<E: CheckEnv> CheckService<E> {
    /// Bind all dependencies of the checker.
    #[must_use = "use the constructed checker to validate the request"]
    pub const fn new(
        syntax: E::Syntax,
        catalog: E::Catalog,
        operators: E::Operators,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            syntax,
            catalog,
            operators,
            instruments,
        }
    }

    /// Link the retained source and validate the resulting declarations.
    fn finish(
        &self,
        request: QueryRequest,
        root: WrittenProgram,
        modules: ParsedModules,
    ) -> Result<CheckedQuery, CheckError> {
        let find_operator = |word: OperatorWord<'_>| self.operators.find(word);
        let lookup_relation =
            |name: QueryView<'_>| self.catalog.relation_named(<&str>::from(name).into());
        let linking = self
            .instruments
            .enter(PointName::from(RyoqlPoint::CheckLink));
        let linked = link_with_observations(
            &find_operator,
            &request.text,
            root.clone(),
            crate::parse::service::fragments(&modules),
            &request.observations,
        );
        self.instruments.leave(linking, &[]);
        let linked = linked.map_err(
            |crate::linking::errors::LinkingError::Located { origin, message }| {
                CheckError::Located {
                    error: Box::new(CheckError::Invalid {
                        span: origin.span,
                        message,
                    }),
                    origin,
                }
            },
        )?;
        let checking_inputs = self
            .instruments
            .enter(PointName::from(RyoqlPoint::CheckInputs));
        let inputs = validate_inputs(
            &lookup_relation,
            &request.named,
            &request.hosted,
            &request.observations,
        );
        self.instruments.leave(checking_inputs, &[]);
        inputs.map_err(|why| CheckError::ObservationInputs {
            message: why.to_string().into(),
        })?;
        let start = self
            .instruments
            .enter(PointName::from(RyoqlPoint::CheckValidate));
        let result = validate_with_observations(
            &linked,
            &lookup_relation,
            &request.hosted,
            &request.named,
            QuerySpan {
                start: 0.into(),
                end: <&str>::from(crate::syntax::service::root(&request.text))
                    .len()
                    .into(),
            },
            &find_operator,
            &request.observations,
        )
        .map_err(validation_error)
        .and_then(|()| {
            linked
                .parameters
                .iter()
                .map(|decl| {
                    parameter_kind_named(crate::program::service::spelling(&decl.kind))
                        .map(|kind| PlanParameter {
                            name: crate::program::service::spelling(&decl.parameter)
                                .to_owned()
                                .into(),
                            kind,
                        })
                        .ok_or_else(|| CheckError::Invalid {
                            span: decl.span,
                            message: format!(
                                "no parameter type `{}`",
                                crate::program::service::spelling(&decl.kind)
                            )
                            .into(),
                        })
                })
                .collect()
        });
        self.instruments.leave(start, &[]);
        Ok(CheckedQuery {
            source: crate::syntax::service::root_id(&request.text).clone(),
            root,
            modules,
            linked,
            parameters: result?,
            observations: request.observations,
            hosted: request.hosted,
            named: request.named,
        })
    }
}
/// Preserve byte ranges and original source identity from the reader.
fn syntax_error(value: SyntaxError) -> CheckError {
    match value {
        SyntaxError::Unreadable { span, message } => CheckError::Syntax { span, message },
        SyntaxError::Located { origin, message } => CheckError::Located {
            error: Box::new(CheckError::Syntax {
                span: origin.span,
                message,
            }),
            origin,
        },
    }
}
/// Project validation errors into public checker diagnostics.
fn validation_error(error: ValidationError) -> CheckError {
    match error {
        ValidationError::Located { origin, error } => CheckError::Located {
            origin,
            error: Box::new(validation_error(*error)),
        },
        ValidationError::UnknownRelation { name, span } => {
            CheckError::UnknownRelation { name, span }
        }
        ValidationError::JoinNeedsColumns { span }
        | ValidationError::BlankObservation { span }
        | ValidationError::UnknownStep { span, .. }
        | ValidationError::MissingArgument { span, .. }
        | ValidationError::UnknownParameter { span, .. }
        | ValidationError::UnknownOperation { span, .. }
        | ValidationError::DuplicateObservation { span, .. }
        | ValidationError::DuplicateStep { span, .. }
        | ValidationError::IncompatibleNamed { span, .. } => CheckError::Invalid {
            span,
            message: error.to_string().into(),
        },
    }
}
impl<E: CheckEnv> Check for CheckService<E> {
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        let point = PointName::from(RyoqlPoint::Check);
        let start = self.instruments.enter(point);
        let result = self
            .syntax
            .read_bundle(&request.text)
            .map_err(syntax_error)
            .and_then(|bundle| self.finish(request, bundle.root, bundle.fragments.into()));
        self.instruments.outcome(
            point,
            if result.is_ok() {
                super::constants::ACCEPTED_OUTCOME
            } else {
                super::constants::REFUSED_OUTCOME
            },
        );
        self.instruments.leave(start, &[]);
        result
    }
    fn check_parsed(
        &self,
        request: QueryRequest,
        modules: &ParsedModules,
    ) -> Result<CheckedQuery, CheckError> {
        let point = PointName::from(RyoqlPoint::CheckParsed);
        let start = self.instruments.enter(point);
        let result = self
            .syntax
            .read_root(&request.text)
            .map_err(syntax_error)
            .and_then(|root| self.finish(request, root, modules.clone()));
        self.instruments.outcome(
            point,
            if result.is_ok() {
                super::constants::ACCEPTED_OUTCOME
            } else {
                super::constants::REFUSED_OUTCOME
            },
        );
        self.instruments.leave(start, &[]);
        result
    }
    fn locate(&self, query: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        let start = self.instruments.enter(PointName::from(RyoqlPoint::Locate));
        let attribution = crate::conditions::service::located(&query.linked, word);
        self.instruments.leave(start, &[]);
        attribution
    }
    fn summary(&self, query: &CheckedQuery) -> QuerySummary {
        let start = self
            .instruments
            .enter(PointName::from(RyoqlPoint::CheckSummary));
        let find_operator = |word: OperatorWord<'_>| self.operators.find(word);
        let resolve_relation = |written: QueryView<'_>| match self
            .catalog
            .relation_named(<&str>::from(written).into())
        {
            RelationLookup::Found(relation) => Some(RelationName::from(
                <&str>::from(self.catalog.name(relation)).to_owned(),
            )),
            RelationLookup::NotARelation => None,
        };
        let result = QuerySummary {
            relations: relations_read(
                &resolve_relation,
                &find_operator,
                &query.named,
                &query.linked,
            ),
            operators: operators_used(&find_operator, &query.linked),
        };
        self.instruments.leave(start, &[]);
        result
    }
}
/// Borrow the name of an input binding.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn observation_binding_name_text(name: &ObservationBindingName) -> QueryView<'_> {
    crate::program::service::spelling(name).into()
}
/// Borrow the name of a written observation.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn observation_name_text(name: &ObservationName) -> QueryView<'_> {
    crate::program::service::spelling(name).into()
}

use crate::query_tokens::types::OwnedSpelling;

impl std::fmt::Display for RefusalMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.as_ref().0)
    }
}
use super::types::RefusalMessage;
impl From<String> for ObservationBindingName {
    fn from(value: String) -> Self {
        Self::from(OwnedSpelling(value.into_boxed_str()))
    }
}
impl From<ObservationBindingName> for String {
    fn from(value: ObservationBindingName) -> Self {
        OwnedSpelling::from(value).0.into_string()
    }
}
impl From<String> for RefusalMessage {
    fn from(value: String) -> Self {
        Self::from(OwnedSpelling(value.into_boxed_str()))
    }
}
impl From<RefusalMessage> for String {
    fn from(value: RefusalMessage) -> Self {
        OwnedSpelling::from(value).0.into_string()
    }
}
impl From<String> for ObservationName {
    fn from(value: String) -> Self {
        Self::from(OwnedSpelling(value.into_boxed_str()))
    }
}
impl From<ObservationName> for String {
    fn from(value: ObservationName) -> Self {
        OwnedSpelling::from(value).0.into_string()
    }
}

impl From<CheckError> for RefusedQuery {
    fn from(value: CheckError) -> Self {
        let (kind, message, span) = match value {
            CheckError::Located { origin, error } => {
                let mut refusal = Self::from(*error);
                if refusal.origin == Attribution::Unlocated {
                    refusal.origin = Attribution::Located(origin);
                }
                return refusal;
            }
            CheckError::ObservationInputs { message } => (
                RefusedKind::Invalid,
                message,
                QuerySpan {
                    start: 0.into(),
                    end: 0.into(),
                },
            ),
            CheckError::Invalid { message, span } => (RefusedKind::Invalid, message, span),
            CheckError::Syntax { message, span } => (RefusedKind::Syntax, message, span),
            CheckError::Type { message, span } => (RefusedKind::Type, message, span),
            CheckError::UnknownRelation { name, span } => (
                RefusedKind::UnknownRelation,
                String::from(name).into(),
                span,
            ),
        };
        Self {
            kind,
            message,
            span,
            origin: Attribution::Unlocated,
        }
    }
}
impl std::fmt::Display for RefusedQuery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = &self.message;
        match self.kind {
            RefusedKind::Syntax => write!(f, "{message} at byte {}", usize::from(self.span.start)),
            RefusedKind::UnknownRelation => write!(f, "no relation named `{message}`"),
            RefusedKind::Invalid | RefusedKind::Type => write!(f, "{message}"),
        }
    }
}
use super::types::{RefusedKind, RefusedQuery};
