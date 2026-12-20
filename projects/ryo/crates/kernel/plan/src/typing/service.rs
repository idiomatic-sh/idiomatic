//! Typing service: validates column kinds, scopes, closed words, and literal regexes in `judge`.
use crate::lower::constants::PlanCount;
use crate::lower::constants::PlanPoint;
use crate::statement_typing::interface::StatementTypingServicePort as _;
use crate::typing::errors::TypingError;
use crate::typing::interface::TypingServicePort;
use crate::typing::types::StepLabel;
use crate::typing::types::{
    ClosedWordSet, LocatedFault, NativeEdges, PreparedTyping, TypedQuery, TypedStep,
};
use crate::typing_sessions::interface::TypingSessionsServicePort;
use instrumentation::Instruments;
use instrumentation::MeasurementCount;
use ryo_operators::prepare::types::StepScope;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::NameRef;
use ryo_relations::catalog::types::RowScope;
use ryo_relations::catalog::types::SourceLookup;
use ryo_relations::catalog::types::TreeReading;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::description::types::ColumnDescription;
use ryo_relations::description::types::RelationName;
use ryo_relations::terms::interface::TermsServicePort;
use ryo_relations::terms::types::Vocabulary;
use ryo_relations::terms::types::WordBlock;
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_ryoql::query_syntax::types::Joining;
use ryo_ryoql::query_syntax::types::SourceReference;
use ryo_ryoql::query_tokens::types::Attribution;
use ryo_ryoql::query_tokens::types::RefusalMessage;
use ryo_ryoql::query_tokens::types::StepName;
use ryo_table::table::types::ColumnName;
use std::collections::HashMap;

impl From<LocatedFault> for CheckError {
    fn from(value: LocatedFault) -> Self {
        let message = RefusalMessage::from(value.error.to_string());
        let inner = match value.error {
            TypingError::FragmentContract { origin, .. } => {
                let span = origin.span;
                return Self::Located {
                    origin: *origin,
                    error: Box::new(Self::Invalid { span, message }),
                };
            }
            TypingError::KindMismatch { span }
            | TypingError::OrderNotNumber { span, .. }
            | TypingError::NotText { span, .. }
            | TypingError::NaturalLtNotText { span, .. }
            | TypingError::StartsWithNotText { span, .. }
            | TypingError::EndsWithNotText { span, .. }
            | TypingError::UnknownWord { span, .. } => Self::Type { span, message },
            TypingError::UnknownRelation { name, span } => Self::UnknownRelation {
                name: RelationName::from(String::from(name)),
                span,
            },
            TypingError::SemanticArgument { span, .. }
            | TypingError::CrossFileSemantic { span }
            | TypingError::InvalidSemanticLiteral { span }
            | TypingError::SpanBoundsArgument { span, .. }
            | TypingError::SourceMatchesArgument { span, .. }
            | TypingError::CrossFileSourceMatches { span }
            | TypingError::SourceMatchesLinePair { span }
            | TypingError::SourceMatchesCapturePair { span }
            | TypingError::SourceMatchesCaptureMissing { span, .. }
            | TypingError::SpanArgument { span, .. }
            | TypingError::CrossFileSpan { span }
            | TypingError::CrossFileSpanKey { span }
            | TypingError::MixedVertices { span }
            | TypingError::DuplicateOutput { span, .. }
            | TypingError::InvalidRegex { span, .. }
            | TypingError::UnknownStep { span, .. }
            | TypingError::UnknownColumn { span, .. }
            | TypingError::NegatedCondition { span }
            | TypingError::UnknownSide { span, .. }
            | TypingError::UnknownSideColumn { span, .. }
            | TypingError::WrittenRowWidth { span, .. }
            | TypingError::FunctionArity { span, .. }
            | TypingError::BadArgument { span, .. } => Self::Invalid { span, message },
        };
        match value.origin {
            Attribution::Located(origin) => Self::Located {
                origin,
                error: Box::new(inner),
            },
            Attribution::Unlocated => inner,
        }
    }
}

/// Concrete [`TypingServicePort`] service backed by injected collaborators and `Instruments`.
#[derive(Debug)]
pub(super) struct TypingService<C, D, T, S, I> {
    /// Built-in relation catalog.
    catalog: C,
    /// Column descriptions for vocabulary lookup.
    description: D,
    /// Closed vocabulary terms for `UnknownWord`.
    terms: T,
    /// Bind statement checks for the current query.
    sessions: S,
    /// Measure query checks.
    instruments: I,
}

impl<C, D, T, S, I> TypingService<C, D, T, S, I>
where
    C: CatalogServicePort,
    D: DescriptionServicePort,
    T: TermsServicePort,
    S: TypingSessionsServicePort,
    I: Instruments,
{
    /// Construct the typing service with its collaborators and measuring adapter.
    #[must_use = "Constructing TypingService has no effect unless the service is used."]
    pub(super) const fn new(
        catalog: C,
        description: D,
        terms: T,
        sessions: S,
        instruments: I,
    ) -> Self {
        Self {
            catalog,
            description,
            terms,
            sessions,
            instruments,
        }
    }

    /// Resolve all catalog relations, hosted shapes, and closed vocabularies needed for `query`.
    fn prepare_query<'q>(&self, query: &'q CheckedQuery) -> PreparedTyping<'q> {
        let mut steps = Vec::with_capacity(query.hosted.len() + query.linked.steps.len());
        for host in &query.hosted {
            let fields = host
                .columns
                .iter()
                .map(|col| ColumnDescription {
                    name: ColumnName::from(col.name.as_ref().to_owned()),
                    kind: self.catalog.host_cell_kind(col.kind),
                    words: Vocabulary::Open,
                })
                .collect();
            steps.push(TypedStep {
                name: StepLabel::Input,
                fields,
                scope: StepScope::CrossFile,
                native_edges: NativeEdges::Other,
            });
        }
        let mut catalog_steps = HashMap::new();
        let mut closed_words = HashMap::new();
        for name in referenced_relation_names(query) {
            self.record_catalog_step(name, &mut catalog_steps, &mut closed_words);
        }
        PreparedTyping {
            query,
            catalog_steps,
            closed_words,
            hosted: steps,
        }
    }

    /// Resolve a built-in catalog relation and any closed vocabularies on its columns.
    fn record_catalog_step(
        &self,
        name: NameRef<'_>,
        catalog_steps: &mut HashMap<RelationName, TypedStep>,
        closed_words: &mut HashMap<WordBlock, ClosedWordSet>,
    ) {
        let key = RelationName::from(<&str>::from(name).to_owned());
        if catalog_steps.contains_key(&key) {
            return;
        }
        let SourceLookup::Found(shape) = self.catalog.resolve(name) else {
            return;
        };
        let fields = self.description.describe(
            self.catalog
                .declared_fields(shape.relation)
                .iter()
                .map(|&column| self.catalog.field(column)),
        );
        for field in &fields.0 {
            if let Vocabulary::Closed(block) = field.words {
                let _entry = closed_words.entry(block).or_insert_with(|| ClosedWordSet {
                    owner: self.terms.owner_of(block),
                    words: self.terms.words_of(block).0,
                });
            }
        }
        let scope = match shape.scope {
            RowScope::File => StepScope::PerFile,
            RowScope::Project => StepScope::CrossFile,
        };
        let native_edges = if shape.reading == TreeReading::Edges {
            NativeEdges::Native
        } else {
            NativeEdges::Other
        };
        let _prev = catalog_steps.insert(
            key,
            TypedStep {
                name: StepLabel::Input,
                fields: fields.0,
                scope,
                native_edges,
            },
        );
    }
}

impl<C, D, T, S, I> TypingServicePort for TypingService<C, D, T, S, I>
where
    C: CatalogServicePort + Send + Sync,
    D: DescriptionServicePort + Send + Sync,
    T: TermsServicePort + Send + Sync,
    S: TypingSessionsServicePort,
    I: Instruments,
{
    fn check(&self, query: &CheckedQuery) -> Result<TypedQuery, Box<LocatedFault>> {
        let instruments = &self.instruments;
        let start = instruments.enter(PlanPoint::Typing.into());
        let prepared = self.prepare_query(query);
        let result = self.sessions.session().run_typing(prepared);
        let typed_steps = match &result {
            Ok(typed) => typed.steps,
            Err(refusal) => refusal.steps,
        };
        instruments.leave(
            start,
            &[MeasurementCount {
                name: PlanCount::RowsIn.into(),
                value: u64::from(typed_steps).into(),
            }],
        );
        result.map_err(|refusal| refusal.fault)
    }
}

/// Collect every relation name referenced anywhere in `query`.
fn referenced_relation_names(query: &CheckedQuery) -> Vec<NameRef<'_>> {
    let mut names = Vec::new();
    for step in &query.linked.steps {
        match &step.expression {
            Expression::Select(select) => {
                if let SourceReference::Relation(rel) = &select.from.reference {
                    names.push(NameRef::from(rel.as_ref()));
                }
                if let Joining::Joined(join) = &select.join
                    && let SourceReference::Relation(rel) = &join.source.reference
                {
                    names.push(NameRef::from(rel.as_ref()));
                }
            }
            Expression::Call(call) => {
                for arg in &call.arguments {
                    if let ArgumentValue::Text(rel) = &arg.value {
                        names.push(NameRef::from(rel.as_ref()));
                    }
                }
            }
        }
    }
    for contract in &query.linked.fragment_contracts {
        for input in &contract.inputs {
            if let ArgumentValue::Text(rel) = &input.value {
                names.push(NameRef::from(rel.as_ref()));
            }
        }
    }
    for obs in &query.observations {
        names.push(NameRef::from(obs.name.as_ref()));
    }
    names
}

impl<'a> From<&'a StepLabel> for Option<&'a StepName> {
    fn from(label: &'a StepLabel) -> Self {
        match label {
            StepLabel::Input => None,
            StepLabel::Named(name) => Some(name),
        }
    }
}

impl AsRef<CheckedQuery> for PreparedTyping<'_> {
    fn as_ref(&self) -> &CheckedQuery {
        self.query
    }
}
