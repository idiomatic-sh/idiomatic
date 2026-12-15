//! Spec-aligned [`SdkRefusal`], [`SdkHeadings`], and single-probe [`FixedBudgetMemory`] adapters.
use super::constants::ROOT_SOURCE_ID;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_language::LanguageConnection;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_query::outbound::memory::errors::MemoryError;
use ryo_query::outbound::query_headings::types::Heading;
use ryo_query::{
    MemoryBytes, MemoryOutboundPort, Message, QueryHeadingsError, QueryHeadingsOutboundPort,
    Refusal, RefusalOutboundPort,
};
use ryo_relations::description::types::{HostedRelation, KindVocabularies, RelationName};
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::{
    Attribution, ByteOffset, Check, CheckError, NamedRelationSchema, QueryOrigin,
    QueryRequest as RyoQlCheckRequest, QuerySpan, RefusalMessage, RefusedQuery, RyoQlQuery,
};
use ryo_table::table::types::{ColumnName, ShapeColumn};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;
use std::sync::Arc;

/// Classification of whether an attribution points to the root query or an external/traced module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OriginScope {
    /// Attribution points directly to the root query with no call trace.
    Root,
    /// Attribution points to an imported module or carries a non-empty call trace.
    External,
}

/// Classifies whether `origin` points to an imported module or carries a non-empty macro/call trace.
fn origin_scope(origin: &QueryOrigin) -> OriginScope {
    if <&str>::from(ryo_ql_syntax::query_source_id_text(&origin.source_id)) != ROOT_SOURCE_ID
        || !ryo_ql_syntax::sites(&origin.trace).is_empty()
    {
        OriginScope::External
    } else {
        OriginScope::Root
    }
}

/// Translates `ValidateUseCase` answers into `ryo_query`'s [`RefusalOutboundPort`] span attributions.
#[derive(Debug)]
pub(crate) struct SdkRefusal<V> {
    /// Composed validator explaining refused rule queries.
    validator: V,
}

impl<V> SdkRefusal<V> {
    /// Wraps `validator` as a [`RefusalOutboundPort`].
    #[must_use = "pass SdkRefusal into PipelineParts or RowsPorts"]
    pub(crate) const fn new(validator: V) -> Self {
        Self { validator }
    }
}

impl<V: ValidateUseCase> RefusalOutboundPort for SdkRefusal<V> {
    fn refusal(&self, query: &RyoQlQuery, hosted: &[HostedRelation]) -> Refusal {
        let root_len = <&str>::from(ryo_ql_syntax::root(query)).len();
        let whole = QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(root_len),
        };
        let request = ValidateRequest {
            text: query.clone(),
            hosted: hosted.to_vec(),
            observations: Vec::new(),
            named: Vec::new(),
        };
        match self.validator.validate(request) {
            Ok(_) => Refusal::Unspanned,
            Err(ValidateError::Refused { error }) => Refusal::Spanned(error),
            Err(ValidateError::Uncompilable { error }) => {
                let rendered = error.to_string();
                let diagnostic = match error.origin {
                    Attribution::Located(origin)
                        if origin_scope(&origin) == OriginScope::External =>
                    {
                        let invalid = CheckError::Invalid {
                            span: error.span,
                            message: error.message,
                        };
                        CheckError::Located {
                            origin,
                            error: Box::new(invalid),
                        }
                    }
                    Attribution::Located(_) | Attribution::Unlocated => CheckError::Invalid {
                        span: whole,
                        message: RefusalMessage::from(rendered),
                    },
                };
                Refusal::Spanned(RefusedQuery::from(diagnostic))
            }
            Err(ValidateError::UnknownKind {
                reason,
                origin,
                span,
            }) => {
                let invalid = CheckError::Invalid {
                    span,
                    message: reason,
                };
                let diagnostic = match origin {
                    Attribution::Located(origin)
                        if origin_scope(&origin) == OriginScope::External =>
                    {
                        CheckError::Located {
                            origin,
                            error: Box::new(invalid),
                        }
                    }
                    Attribution::Located(_) | Attribution::Unlocated => invalid,
                };
                Refusal::Spanned(RefusedQuery::from(diagnostic))
            }
        }
    }
}

/// Pre-computes deduplicated named relation schemas across `connections`, refusing conflicting
/// column definitions across languages.
pub(crate) fn collect_named_declarations(
    connections: &[LanguageConnection],
) -> Result<Vec<NamedRelationSchema>, Message> {
    let mut declared: Vec<NamedRelationSchema> = Vec::new();
    for connection in connections {
        for rel in connection.walk().named_declarations() {
            let name = RelationName::from(String::from(<&str>::from(rel.name)));
            let columns: Vec<ShapeColumn> = rel
                .columns
                .iter()
                .map(|col| ShapeColumn {
                    name: ColumnName::from(String::from(<&str>::from(col.name))),
                    kind: col.kind,
                })
                .collect();
            if let Some(existing) = declared.iter().find(|entry| entry.name == name) {
                if existing.columns != columns {
                    return Err(Message::from(format!(
                        "conflicting named relation `{}` declared with different columns",
                        name.as_ref()
                    )));
                }
                continue;
            }
            declared.push(NamedRelationSchema { name, columns });
        }
    }
    Ok(declared)
}

/// Ordered projection headings over the caller’s shared checker and lowering service.
///
/// Pre-computes named declarations once at construction, judges with an empty kind vocabulary so
/// unknown kinds take the run's direct refusal path, and formats check/refused errors through
/// `RefusedQuery::from(err).to_string()`.
#[derive(Clone)]
pub(crate) struct SdkHeadings<C, L> {
    /// Shared front query checker.
    check: C,
    /// Shared plan lowering and typing judge.
    lower: L,
    /// Pre-computed named relation schemas across all linked languages.
    named: Vec<NamedRelationSchema>,
}

impl<C, L> Debug for SdkHeadings<C, L> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(SdkHeadings))
            .finish_non_exhaustive()
    }
}

impl<C, L> SdkHeadings<C, L> {
    /// Builds a headings resolver over `check`, `lower`, and pre-computed `named` schemas.
    #[must_use = "pass SdkHeadings into RowsPorts"]
    pub(crate) const fn new(check: C, lower: L, named: Vec<NamedRelationSchema>) -> Self {
        Self {
            check,
            lower,
            named,
        }
    }
}

impl<C: Check, L: LowerServicePort> QueryHeadingsOutboundPort for SdkHeadings<C, L> {
    fn headings(&self, query: &RyoQlQuery) -> Result<Vec<Heading>, QueryHeadingsError> {
        let root_text: &str = ryo_ql_syntax::root(query).into();
        if root_text.trim().is_empty() {
            return Err(QueryHeadingsError::BlankQuery);
        }
        let checked = self
            .check
            .check(RyoQlCheckRequest {
                text: query.clone(),
                hosted: Vec::new(),
                observations: Vec::new(),
                named: self.named.clone(),
            })
            .map_err(|err| QueryHeadingsError::Refused {
                reason: Message::from(RefusedQuery::from(err).to_string()),
            })?;
        let judged = self
            .lower
            .judge(&checked, &KindVocabularies(Vec::new()))
            .map_err(|err| match err {
                PlanError::Refused(check_err) => QueryHeadingsError::Refused {
                    reason: Message::from(RefusedQuery::from(check_err).to_string()),
                },
                other @ (PlanError::Admission { .. }
                | PlanError::MissingEmit
                | PlanError::UnknownKind(_)
                | PlanError::Unplanned(_)
                | PlanError::UnplannedPack(_)) => QueryHeadingsError::Refused {
                    reason: Message::from(other.to_string()),
                },
            })?;
        Ok(judged
            .headings
            .into_iter()
            .map(|col| Heading::from(col.as_ref()))
            .collect())
    }
}

/// Shares one [`MemoryOutboundPort`] between the rule budget and `FixedBudgetMemory`.
#[derive(Debug)]
pub(crate) struct SharedMemory<M>(Arc<M>);

impl<M> SharedMemory<M> {
    /// Wraps `memory` in a shared handle.
    #[must_use = "share the memory probe between rule and row checks"]
    pub(crate) fn new(memory: M) -> Self {
        Self(Arc::new(memory))
    }
}

impl<M> Clone for SharedMemory<M> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<M: MemoryOutboundPort> MemoryOutboundPort for SharedMemory<M> {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        self.0.budget()
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        self.0.resident_bytes()
    }
}

/// Memory port adapter returning one pre-probed `MemoryBytes` budget while forwarding live
/// `resident_bytes()` checks to `inner`, guaranteeing `memory.budget()` is probed exactly once and
/// row and rule checks enforce the same limit.
#[derive(Debug)]
pub(crate) struct FixedBudgetMemory<M> {
    /// Underlying live resident-memory probe.
    inner: M,
    /// Captured budget from the single `budget()` probe.
    captured: MemoryBytes,
}

impl<M> FixedBudgetMemory<M> {
    /// Wraps `inner` with its single captured `budget`.
    #[must_use = "pass FixedBudgetMemory into RowsPorts"]
    pub(crate) const fn new(inner: M, captured: MemoryBytes) -> Self {
        Self { inner, captured }
    }
}

impl<M: MemoryOutboundPort> MemoryOutboundPort for FixedBudgetMemory<M> {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        Ok(self.captured)
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        self.inner.resident_bytes()
    }
}
