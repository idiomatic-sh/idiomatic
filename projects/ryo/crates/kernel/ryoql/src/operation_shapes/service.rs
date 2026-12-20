//! Argument positions and ordered names actually read by a program.
use super::interface::OperationShapesServicePort;
use super::types::OperatorsUsed;
use crate::program::types::WrittenProgram;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::Joining;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::operator_catalog::types::OperatorLookup;
use ryo_operators::operator_catalog::types::OperatorName;

/// Resolve distinct written operators in first-use order.
#[derive(Debug)]
pub(super) struct OperationShapesService<O, I> {
    /// Shared operator vocabulary.
    operators: O,
    /// Instruments selected for the checker.
    instruments: I,
}
impl<O: OperatorCatalogServicePort + Send + Sync, I: Instruments> OperationShapesService<O, I> {
    /// Borrow the same collaborators as the enclosing summary.
    pub(super) const fn new(operators: O, instruments: I) -> Self {
        Self {
            operators,
            instruments,
        }
    }
}
impl<O: OperatorCatalogServicePort + Send + Sync, I: Instruments> OperationShapesServicePort
    for OperationShapesService<O, I>
{
    /// Collect all operators used by `program` in first-use order.
    fn operators_used(&self, program: &WrittenProgram) -> OperatorsUsed {
        let point = concat!(module_path!(), stringify!(::operators_used)).into();
        self.instruments.measure(point, || {
            let mut used = Vec::new();
            for step in &program.steps {
                let operator = match &step.expression {
                    Expression::Select(select) if matches!(select.join, Joining::Joined(_)) => {
                        Some(OperatorName::Join)
                    }
                    Expression::Select(_) => Some(OperatorName::Select),
                    Expression::Call(call) => {
                        match self.operators.find(call.name.as_ref().into()) {
                            OperatorLookup::Named(name) => Some(name),
                            OperatorLookup::Unknown => None,
                        }
                    }
                };
                if let Some(operator) = operator
                    && !used.contains(&operator)
                {
                    used.push(operator);
                }
            }
            OperatorsUsed(used)
        })
    }
}
