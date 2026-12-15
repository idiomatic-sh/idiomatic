//! Locate the unique comparison between a kind column and the requested spelling.
use super::interface::Conditions;
use crate::parse::types::RyoqlPoint;
use crate::program::service::spelling;
use crate::program::types::{LetStep, WrittenProgram};
use crate::query_syntax::types::{Condition, Expression, WrittenOperand};
use crate::query_tokens::types::StepIdentity;
use crate::query_tokens::types::{Attribution, QuerySpan, QueryView};
use instrumentation::{Instruments, PointName};
use std::ops::ControlFlow;

/// Visit matching comparisons until the caller has enough evidence.
fn visit(
    conditions: &[Condition],
    word: QueryView<'_>,
    found: &mut impl FnMut(QuerySpan) -> ControlFlow<()>,
) -> ControlFlow<()> {
    for condition in conditions {
        match condition {
            Condition::Test(filter) => {
                let kind = |operand: &WrittenOperand| matches!(operand, WrittenOperand::Column(read) if read.column.as_ref() == crate::ryo_ql_syntax::constants::KIND_COLUMN);
                let text = |operand: &WrittenOperand| matches!(operand, WrittenOperand::Text(literal) if spelling(literal) == <&str>::from(word));
                if (kind(&filter.left) && text(&filter.right))
                    || (kind(&filter.right) && text(&filter.left))
                {
                    found(filter.span)?;
                }
            }
            Condition::Any(alternatives) => {
                for branch in alternatives {
                    visit(branch, word, found)?;
                }
            }
            Condition::Not(inner) => visit(inner, word, found)?,
        }
    }
    ControlFlow::Continue(())
}

/// Attribute a unique comparison in a linked query to the original document.
#[derive(Debug)]
pub struct ConditionSitesService<I> {
    /// Instruments selected for the checker.
    instruments: I,
}
impl<I: Instruments> ConditionSitesService<I> {
    /// Bind source attribution to the checker instrumentation.
    #[must_use = "use the locator to attribute kind comparisons"]
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> Conditions for ConditionSitesService<I> {
    fn located(&self, program: &WrittenProgram, word: QueryView<'_>) -> Attribution {
        self.instruments
            .measure(PointName::from(RyoqlPoint::Locate), || {
                let mut selected = None;
                for step in &program.steps {
                    if let Expression::Select(select) = &step.expression {
                        let found = visit(&select.filters, word, &mut |span| {
                            if selected.replace((step, span)).is_some() {
                                ControlFlow::Break(())
                            } else {
                                ControlFlow::Continue(())
                            }
                        });
                        if found.is_break() {
                            return Attribution::Unlocated;
                        }
                    }
                }
                let Some((LetStep { name, .. }, span)) = selected else {
                    return Attribution::Unlocated;
                };
                match Option::<StepIdentity>::from(name.1)
                    .and_then(|identity| program.step_origins.get(&identity))
                {
                    Some(origin) => {
                        let mut origin = origin.clone();
                        origin.span = span;
                        Attribution::Located(origin)
                    }
                    None => Attribution::Unlocated,
                }
            })
    }
}
