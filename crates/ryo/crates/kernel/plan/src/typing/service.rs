//! Typing service: validates column kinds, scopes, closed words, and literal regexes in `judge`.

use crate::lower::constants::PlanPoint;
use crate::typing::concepts::calls::service::type_call;
use crate::typing::concepts::checks::service::find_column;
use crate::typing::concepts::resolve::service::{find_step, new_typing_state, step_identity};
use crate::typing::concepts::select::service::{
    check_fragment_inputs, check_fragment_output, type_select,
};
use crate::typing::constants::ROWS_IN;
use crate::typing::errors::TypingError;
use crate::typing::interface::{Typing, TypingContext};
use crate::typing::types::{
    ColumnKey, LocatedFault, NativeEdges, TypedColumn, TypedQuery, TypedStep, TypingAccess,
    TypingState,
};
use instrumentation::{Instruments, MeasurementCount};
use ryo_operators::{StepCount, StepScope};
use ryo_relations::{
    Catalog, Description, HostKind, NameRef, RelationLookup, RelationName, RowScope, Terms,
    TreeReading, WordBlock,
};
use ryo_ryoql::{Attribution, CheckError, CheckedQuery, Expression, RefusalMessage};
use ryo_table::{CellKind, ColumnName, NameText};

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

/// Concrete [`Typing`] service instrumented by `I`.
pub(crate) struct TypingService<I> {
    /// Measuring adapter injected at construction.
    instruments: I,
}

impl<I> TypingService<I> {
    /// Construct the typing service with its measuring adapter.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<C, D, T> TypingContext for TypingAccess<'_, C, D, T>
where
    C: Catalog,
    D: Description,
    T: Terms,
{
    fn catalog_step(&self, name: NameRef<'_>) -> Option<TypedStep> {
        let RelationLookup::Found(rel) = self.catalog.relation_named(name) else {
            return None;
        };
        let fields = self
            .catalog
            .columns(rel)
            .iter()
            .map(|&col| {
                let col_name: &str = self.catalog.column_name(col).into();
                TypedColumn {
                    name: ColumnName::from(col_name.to_owned()),
                    kind: self.catalog.kind(col),
                    words: self.description.vocabulary_of(col),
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
        Some(TypedStep {
            name: None,
            fields,
            scope,
            native_edges,
        })
    }

    fn host_cell_kind(&self, kind: HostKind) -> CellKind {
        self.catalog.host_cell_kind(kind)
    }

    fn term_words(&self, block: WordBlock) -> Vec<NameText<'static>> {
        self.terms.words_of(block)
    }

    fn term_owner(&self, block: WordBlock) -> NameText<'static> {
        self.terms.owner_of(block)
    }
}

impl<I> Typing for TypingService<I>
where
    I: Instruments,
{
    fn check<E>(&self, query: &CheckedQuery, context: &E) -> Result<TypedQuery, Box<LocatedFault>>
    where
        E: TypingContext,
    {
        let start = self.instruments.enter(PlanPoint::Typing.into());
        let mut checker = new_typing_state(query, context);
        let result = run_typing(&mut checker);
        let typed_steps = checker.step_count.0;
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: ROWS_IN,
                value: u64::try_from(typed_steps).unwrap_or(u64::MAX).into(),
            }],
        );
        result
    }
}

/// Box a located typing fault.
fn box_fault(origin: Attribution, error: TypingError) -> Box<LocatedFault> {
    Box::new(LocatedFault { origin, error })
}

/// Run all typed checks in statement order and verify emit/observation columns.
fn run_typing<E>(state: &mut TypingState<'_, E>) -> Result<TypedQuery, Box<LocatedFault>>
where
    E: TypingContext,
{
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
