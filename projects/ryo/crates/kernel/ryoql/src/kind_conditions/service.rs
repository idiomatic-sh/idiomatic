//! Locate the unique comparison between a kind column and the requested spelling.
use super::interface::KindConditionsServicePort;
use crate::parse::types::RyoqlPoint;
use crate::program::types::LetStep;
use crate::program::types::WrittenProgram;
use crate::query_syntax::types::Condition;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::WrittenOperand;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryView;
use crate::query_tokens::types::StepIdentity;
use instrumentation::Instruments;
use instrumentation::PointName;
use std::ops::ControlFlow;

/// Visit matching comparisons until the caller has enough evidence.
struct Match<'a> {
    /// Step containing the matched comparison.
    step: &'a LetStep,
    /// Byte range in the original source.
    span: QuerySpan,
}
/// Stop at the first matching comparison in the selected step.
fn visit<'a>(
    conditions: &[Condition],
    word: QueryView<'_>,
    step: &'a LetStep,
    selected: &mut Option<Match<'a>>,
) -> ControlFlow<()> {
    for condition in conditions {
        match condition {
            Condition::Test(filter) => {
                let vocabulary = |operand: &WrittenOperand| matches!(operand, WrittenOperand::Column(read) if matches!(read.column.as_ref(), crate::ryo_ql_syntax::constants::KIND_COLUMN | crate::ryo_ql_syntax::constants::FIELD_COLUMN));
                let text = |operand: &WrittenOperand| matches!(operand, WrittenOperand::Text(literal) if literal.as_ref() == <&str>::from(word));
                if ((vocabulary(&filter.left) && text(&filter.right))
                    || (vocabulary(&filter.right) && text(&filter.left)))
                    && selected
                        .replace(Match {
                            step,
                            span: filter.span,
                        })
                        .is_some()
                {
                    return ControlFlow::Break(());
                }
            }
            Condition::Any(alternatives) => {
                for branch in alternatives {
                    visit(branch, word, step, selected)?;
                }
            }
            Condition::Not(inner) => visit(inner, word, step, selected)?,
        }
    }
    ControlFlow::Continue(())
}

/// Attribute a unique comparison in a linked query to the original document.
#[derive(Debug)]
pub(super) struct KindConditionsService<I> {
    /// Instruments selected for the checker.
    instruments: I,
}
impl<I: Instruments> KindConditionsService<I> {
    /// Bind source attribution to the checker instrumentation.
    #[must_use = "use the locator to attribute kind comparisons"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> KindConditionsServicePort for KindConditionsService<I> {
    fn located(&self, program: &WrittenProgram, word: QueryView<'_>) -> Attribution {
        self.instruments
            .measure(PointName::from(RyoqlPoint::Locate), || {
                let mut selected = None;
                for step in &program.steps {
                    if let Expression::Select(select) = &step.expression {
                        let found = visit(&select.filters, word, step, &mut selected);
                        if found.is_break() {
                            return Attribution::Unlocated;
                        }
                    }
                }
                let Some(Match {
                    step: LetStep { name, .. },
                    span,
                }) = selected
                else {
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
