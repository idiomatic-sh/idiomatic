//! Check statement dependencies, fragment contracts and output columns in source order.
use crate::typing::concepts::calls::interface::CallsServicePort;
use crate::typing::concepts::checks::interface::ChecksServicePort;
use crate::typing::concepts::resolve::service as resolve;
use crate::typing::concepts::select::interface::SelectServicePort;
use crate::typing::errors::TypingError;
use crate::typing::types::{LocatedFault, PreparedTyping, TypedQuery, TypingRefusal, TypingState};
use crate::typing_sessions::interface::StatementTypingServicePort;
use instrumentation::Instruments;
use ryo_operators::StepCount;
use ryo_ryoql::{Attribution, Expression};
use ryo_table::table::types::ColumnName;

/// Validate expressions, fragment boundaries and the emitted columns for one program.
#[derive(Debug)]
pub(super) struct StatementTypingService<'i, I, S, C, H> {
    /// Borrow the recorder chosen for the enclosing query.
    instruments: &'i I,
    /// Select expressions and fragment contracts.
    selects: S,
    /// Operator expressions.
    calls: C,
    /// Emitted subject and key columns.
    checks: H,
}

impl<'i, I: Instruments, S: SelectServicePort, C: CallsServicePort, H: ChecksServicePort>
    StatementTypingService<'i, I, S, C, H>
{
    /// Bind the statement and output checks.
    pub(super) const fn new(instruments: &'i I, selects: S, calls: C, checks: H) -> Self {
        Self {
            instruments,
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
            let identity = resolve::step_identity(&let_step.name);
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
        let emit_step = resolve::find_step(state, &program.emit.step)
            .map_err(|error| box_fault(emit_origin.clone(), error))?;
        for obs in &program.observations {
            let _obs_step = resolve::find_step(state, &obs.step)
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

impl<I: Instruments, S: SelectServicePort, C: CallsServicePort, H: ChecksServicePort>
    StatementTypingServicePort for StatementTypingService<'_, I, S, C, H>
{
    fn run_typing(&self, prepared: PreparedTyping<'_>) -> Result<TypedQuery, TypingRefusal> {
        let point = concat!(module_path!(), stringify!(::), stringify!(run_typing)).into();
        self.instruments.measure(point, || {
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
        })
    }
}

/// Box a located typing fault.
fn box_fault(origin: Attribution, error: TypingError) -> Box<LocatedFault> {
    Box::new(LocatedFault { origin, error })
}
