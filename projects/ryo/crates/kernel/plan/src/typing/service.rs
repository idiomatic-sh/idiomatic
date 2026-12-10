//! Typing service: validates column kinds, scopes, closed words, and literal regexes in `judge`.

use crate::lower::constants::{PlanCount, PlanPoint};
use crate::typing::concepts::calls::service::type_call;
use crate::typing::concepts::checks::service::find_column;
use crate::typing::concepts::resolve::service::{find_step, step_identity};
use crate::typing::concepts::select::service::{
    check_fragment_inputs, check_fragment_output, type_select,
};
use crate::typing::errors::TypingError;
use crate::typing::interface::Typing;
use crate::typing::types::{
    ClosedWordSet, ColumnKey, LocatedFault, NativeEdges, TypedColumn, TypedQuery, TypedStep,
    TypedStepCount, TypingState,
};
use instrumentation::{Instruments, MeasurementCount};
use ryo_operators::{StepCount, StepScope};
use ryo_relations::{
    Catalog, Description, NameRef, RelationLookup, RelationName, RowScope, Terms, TreeReading,
    Vocabulary, WordBlock,
};
use ryo_ryoql::check::service::observation_binding_name_text;
use ryo_ryoql::syntax::service::{written_literal_text, written_relation_text};
use ryo_ryoql::{
    ArgumentValue, Attribution, CheckError, CheckedQuery, Expression, Joining, RefusalMessage,
    SourceReference,
};
use ryo_table::ColumnName;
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

/// Concrete [`Typing`] service backed by injected collaborators and `Instruments`.
#[derive(Debug)]
pub struct TypingService<C, D, T, I> {
    /// Built-in relation catalog.
    catalog: C,
    /// Column descriptions for vocabulary lookup.
    description: D,
    /// Closed vocabulary terms for `UnknownWord`.
    terms: T,
    /// Measuring adapter injected at construction.
    instruments: I,
}

impl<C, D, T, I> TypingService<C, D, T, I>
where
    C: Catalog,
    D: Description,
    T: Terms,
{
    /// Construct the typing service with its collaborators and measuring adapter.
    #[must_use = "Constructing TypingService has no effect unless the service is used."]
    pub const fn new(catalog: C, description: D, terms: T, instruments: I) -> Self {
        Self {
            catalog,
            description,
            terms,
            instruments,
        }
    }

    /// Resolve all catalog relations, hosted shapes, and closed vocabularies needed for `query`.
    fn prepare_state<'q>(&self, query: &'q CheckedQuery) -> TypingState<'q> {
        let mut steps = Vec::with_capacity(query.hosted.len() + query.linked.steps.len());
        for host in &query.hosted {
            let fields = host
                .columns
                .iter()
                .map(|col| TypedColumn {
                    name: ColumnName::from(col.name.as_ref().to_owned()),
                    kind: self.catalog.host_cell_kind(col.kind),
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
        let step_count = TypedStepCount(steps.len());
        TypingState {
            query,
            catalog_steps,
            closed_words,
            steps,
            step_count,
            span: query.linked.emit.span,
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
        let RelationLookup::Found(rel) = self.catalog.relation_named(name) else {
            return;
        };
        let fields: Vec<TypedColumn> = self
            .catalog
            .columns(rel)
            .iter()
            .map(|&col| {
                let col_name: &str = self.catalog.column_name(col).into();
                let words = self.description.vocabulary_of(col);
                if let Vocabulary::Closed(block) = words {
                    let _entry = closed_words.entry(block).or_insert_with(|| ClosedWordSet {
                        owner: self.terms.owner_of(block),
                        words: self.terms.words_of(block),
                    });
                }
                TypedColumn {
                    name: ColumnName::from(col_name.to_owned()),
                    kind: self.catalog.kind(col),
                    words,
                }
            })
            .collect();
        let scope = match self.catalog.scope_of(rel) {
            RowScope::File => StepScope::PerFile,
            RowScope::Project => StepScope::CrossFile,
        };
        let native_edges = if self.catalog.tree_reading(rel) == TreeReading::Edges {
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

impl<C, D, T, I> Typing for TypingService<C, D, T, I>
where
    C: Catalog + Send + Sync,
    D: Description + Send + Sync,
    T: Terms + Send + Sync,
    I: Instruments,
{
    fn check(&self, query: &CheckedQuery) -> Result<TypedQuery, Box<LocatedFault>> {
        let start = self.instruments.enter(PlanPoint::Typing.into());
        let mut checker = self.prepare_state(query);
        let result = run_typing(&mut checker);
        let typed_steps = checker.step_count.0;
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: PlanCount::RowsIn.into(),
                value: u64::try_from(typed_steps).unwrap_or(u64::MAX).into(),
            }],
        );
        result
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

/// Run all typed checks in statement order and verify emit/observation columns.
fn run_typing(state: &mut TypingState<'_>) -> Result<TypedQuery, Box<LocatedFault>> {
    let program = &state.query.linked;
    for let_step in &program.steps {
        let identity = step_identity(&let_step.name);
        for contract in program
            .fragment_contracts
            .iter()
            .filter(|contract| Some(contract.first) == identity)
        {
            check_fragment_inputs(state, contract)
                .map_err(|error| box_fault(Attribution::Unlocated, error))?;
        }
        state.span = let_step.span;
        let origin = identity
            .and_then(|id| program.step_origins.get(&id).cloned())
            .map_or(Attribution::Unlocated, Attribution::Located);
        let typed = match &let_step.expression {
            Expression::Select(select) => type_select(state, &let_step.name, select),
            Expression::Call(call) => type_call(state, &let_step.name, call),
        };
        let step = typed.map_err(|error| box_fault(origin.clone(), error))?;
        state.steps.push(step);
        state.step_count.0 += 1;
        for contract in program
            .fragment_contracts
            .iter()
            .filter(|contract| Some(contract.result) == identity)
        {
            check_fragment_output(state, contract)
                .map_err(|error| box_fault(Attribution::Unlocated, error))?;
        }
    }

    state.span = program.emit.span;
    let emit_origin = program.emit_origin.clone();
    let emit_step = find_step(state, &program.emit.step)
        .map_err(|error| box_fault(emit_origin.clone(), error))?;
    let emit_fields = emit_step.fields.clone();
    for obs in &program.observations {
        let _obs_step =
            find_step(state, &obs.step).map_err(|error| box_fault(obs.origin.clone(), error))?;
    }
    let _subject_col = find_column(
        &emit_fields,
        ColumnKey(program.emit.subject.as_ref()),
        state.span,
    )
    .map_err(|error| box_fault(emit_origin.clone(), error))?;
    for key in &program.emit.key {
        let _key_col = find_column(&emit_fields, ColumnKey(key.as_ref()), state.span)
            .map_err(|error| box_fault(emit_origin.clone(), error))?;
    }
    let headings = emit_fields.into_iter().map(|col| col.name).collect();
    Ok(TypedQuery {
        steps: StepCount::from(u64::try_from(state.step_count.0).unwrap_or(u64::MAX)),
        headings,
    })
}
