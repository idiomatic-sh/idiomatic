//! Typing service: validates column kinds, scopes, closed words, and literal regexes in `judge`.

use crate::lower::constants::{PlanCount, PlanPoint};
use crate::typing::concepts::calls::interface::CallsServicePort;
use crate::typing::concepts::checks::interface::ChecksServicePort;
use crate::typing::concepts::resolve::service::{find_step, step_identity};
use crate::typing::concepts::select::interface::SelectServicePort;
use crate::typing::errors::TypingError;
use crate::typing::interface::TypingServicePort;
use crate::typing::types::{
    ClosedWordSet, LocatedFault, NativeEdges, PreparedTyping, TypedQuery, TypedStep, TypingRefusal,
    TypingState,
};
use crate::typing_sessions::interface::{StatementTypingServicePort, TypingSessionsServicePort};
use instrumentation::{Instruments as _, MeasurementCount};
use ryo_operators::{StepCount, StepScope};
use ryo_relations::catalog::interface::ResolveCatalog;
use ryo_relations::catalog::types::SourceLookup;
use ryo_relations::description::interface::DescribeColumns;
use ryo_relations::description::types::ColumnDescription;
use ryo_relations::{
    catalog::types::{NameRef, RowScope, TreeReading},
    description::types::RelationName,
    terms::interface::Terms,
    terms::types::{Vocabulary, WordBlock},
};
use ryo_ryoql::check::service::observation_binding_name_text;
use ryo_ryoql::ryo_ql_syntax::service::{written_literal_text, written_relation_text};
use ryo_ryoql::{
    ArgumentValue, Attribution, CheckError, CheckedQuery, Expression, Joining, RefusalMessage,
    SourceReference,
};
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
pub(crate) struct TypingService<C, D, T, S> {
    /// Built-in relation catalog.
    catalog: C,
    /// Column descriptions for vocabulary lookup.
    description: D,
    /// Closed vocabulary terms for `UnknownWord`.
    terms: T,
    /// Bind statement checks for the current query.
    sessions: S,
}

impl<C, D, T, S> TypingService<C, D, T, S>
where
    C: ResolveCatalog,
    D: DescribeColumns,
    T: Terms,
    S: TypingSessionsServicePort,
{
    /// Construct the typing service with its collaborators and measuring adapter.
    #[must_use = "Constructing TypingService has no effect unless the service is used."]
    pub(crate) const fn new(catalog: C, description: D, terms: T, sessions: S) -> Self {
        Self {
            catalog,
            description,
            terms,
            sessions,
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
                    kind: self.catalog.host_kind(col.kind),
                    words: Vocabulary::Open,
                })
                .collect();
            steps.push(TypedStep {
                name: None,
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
        for field in &fields {
            if let Vocabulary::Closed(block) = field.words {
                let _entry = closed_words.entry(block).or_insert_with(|| ClosedWordSet {
                    owner: self.terms.owner_of(block),
                    words: self.terms.words_of(block),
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
                name: None,
                fields,
                scope,
                native_edges,
            },
        );
    }
}

/// Validate expressions, fragment boundaries and the emitted columns for one program.
#[derive(Debug)]
pub(super) struct StatementTypingService<S, C, H> {
    /// Select expressions and fragment contracts.
    selects: S,
    /// Operator expressions.
    calls: C,
    /// Emitted subject and key columns.
    checks: H,
}

impl<S: SelectServicePort, C: CallsServicePort, H: ChecksServicePort>
    StatementTypingService<S, C, H>
{
    /// Bind the statement and output checks.
    pub(super) const fn new(selects: S, calls: C, checks: H) -> Self {
        Self {
            selects,
            calls,
            checks,
        }
    }

    /// Run all typed checks in statement order and verify emit/observation columns.
    fn check_statements(
        &self,
        state: &mut TypingState<'_>,
    ) -> Result<Vec<ColumnName>, Box<LocatedFault>> {
        let program = &state.query.linked;
        for let_step in &program.steps {
            let identity = step_identity(&let_step.name);
            for contract in program
                .fragment_contracts
                .iter()
                .filter(|contract| Some(contract.first) == identity)
            {
                self.selects
                    .check_fragment_inputs(state, contract)
                    .map_err(|error| box_fault(Attribution::Unlocated, error))?;
            }
            state.span = let_step.span;
            let origin = identity
                .and_then(|id| program.step_origins.get(&id).cloned())
                .map_or(Attribution::Unlocated, Attribution::Located);
            let typed = match &let_step.expression {
                Expression::Select(select) => {
                    self.selects.type_select(state, &let_step.name, select)
                }
                Expression::Call(call) => self.calls.type_call(state, &let_step.name, call),
            };
            let step = typed.map_err(|error| box_fault(origin.clone(), error))?;
            state.steps.push(step);
            for contract in program
                .fragment_contracts
                .iter()
                .filter(|contract| Some(contract.result) == identity)
            {
                self.selects
                    .check_fragment_output(state, contract)
                    .map_err(|error| box_fault(Attribution::Unlocated, error))?;
            }
        }

        state.span = program.emit.span;
        let emit_origin = program.emit_origin.clone();
        let emit_step = find_step(state, &program.emit.step)
            .map_err(|error| box_fault(emit_origin.clone(), error))?;
        for obs in &program.observations {
            let _obs_step = find_step(state, &obs.step)
                .map_err(|error| box_fault(obs.origin.clone(), error))?;
        }
        self.checks
            .output_headings(
                &emit_step.fields,
                &program.emit.subject,
                &program.emit.key,
                state.span,
            )
            .map_err(|error| box_fault(emit_origin, error))
    }
}

impl<S: SelectServicePort, C: CallsServicePort, H: ChecksServicePort> StatementTypingServicePort
    for StatementTypingService<S, C, H>
{
    fn run_typing(&self, prepared: PreparedTyping<'_>) -> Result<TypedQuery, TypingRefusal> {
        let mut state = TypingState {
            query: prepared.query,
            catalog_steps: prepared.catalog_steps,
            closed_words: prepared.closed_words,
            steps: prepared.hosted,
            span: prepared.query.linked.emit.span,
        };
        let result = self.check_statements(&mut state);
        let steps = StepCount::from(u64::try_from(state.steps.len()).unwrap_or(u64::MAX));
        match result {
            Ok(headings) => Ok(TypedQuery { steps, headings }),
            Err(fault) => Err(TypingRefusal { steps, fault }),
        }
    }
}

impl<C, D, T, S> TypingServicePort for TypingService<C, D, T, S>
where
    C: ResolveCatalog + Send + Sync,
    D: DescribeColumns + Send + Sync,
    T: Terms + Send + Sync,
    S: TypingSessionsServicePort,
{
    fn check(&self, query: &CheckedQuery) -> Result<TypedQuery, Box<LocatedFault>> {
        let instruments = self.sessions.instruments();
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
                    names.push(NameRef::from(<&str>::from(written_relation_text(rel))));
                }
                if let Joining::Joined(join) = &select.join
                    && let SourceReference::Relation(rel) = &join.source.reference
                {
                    names.push(NameRef::from(<&str>::from(written_relation_text(rel))));
                }
            }
            Expression::Call(call) => {
                for arg in &call.arguments {
                    if let ArgumentValue::Text(rel) = &arg.value {
                        names.push(NameRef::from(<&str>::from(written_literal_text(rel))));
                    }
                }
            }
        }
    }
    for contract in &query.linked.fragment_contracts {
        for input in &contract.inputs {
            if let ArgumentValue::Text(rel) = &input.value {
                names.push(NameRef::from(<&str>::from(written_literal_text(rel))));
            }
        }
    }
    for obs in &query.observations {
        names.push(NameRef::from(<&str>::from(observation_binding_name_text(
            &obs.name,
        ))));
    }
    names
}

/// Box a located typing fault.
fn box_fault(origin: Attribution, error: TypingError) -> Box<LocatedFault> {
    Box::new(LocatedFault { origin, error })
}
