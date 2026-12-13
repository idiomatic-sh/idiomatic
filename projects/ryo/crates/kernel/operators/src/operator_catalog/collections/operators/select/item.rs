//! Arguments and recipe helpers of the select operator.
use super::types::{SelectArguments, Selection};
use crate::compare::types::Scalar;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::predicate_facts::interface::PredicateFacts as _;
use crate::operator_catalog::concepts::projection_shape::interface::ProjectionShape as _;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{ColumnNumber, Shape};

/// The input steps read by this call, in written order.
fn inputs(arguments: &SelectArguments) -> StepInputs {
    StepInputs(arguments.sources.iter().map(|source| source.step).collect())
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SelectArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    arguments.projected(shapes)
}

/// The prepared predicate used for native input and early-stop decisions.
pub(crate) fn condition(selection: &Selection) -> &Scalar {
    &selection.condition
}

/// Matcher-free recipes can be shared as read-only data by the entire compatible graph.
pub(crate) fn matcher(selection: &Selection) -> Option<&crate::compare::types::BoundComparison> {
    crate::compare::service::matcher(&selection.condition).or_else(|| {
        selection
            .values
            .iter()
            .find_map(crate::compare::service::matcher)
    })
}

/// Give only the retained worker step private 2-bit answer pages for its literal matchers.
pub(crate) fn retain_answers(
    selection: &mut Selection,
    bank: &mut crate::compare::types::AnswerBank,
) {
    crate::compare::service::retain(&mut selection.condition, bank);
    selection
        .values
        .iter_mut()
        .for_each(|value| crate::compare::service::retain(value, bank));
}

/// Fork the regex engines and retain the owner's exact resolved columns and literal IDs.
pub(crate) fn fork(selection: &Selection) -> Selection {
    Selection {
        admission: selection.admission.clone(),
        candidates: selection.candidates.clone(),
        multiplicity: selection.multiplicity,
        condition: crate::compare::service::fork(&selection.condition),
        values: selection
            .values
            .iter()
            .map(crate::compare::service::fork)
            .collect(),
    }
}

/// A keyed select projects only source columns, so its requested output key
/// can constrain its originating input without changing any predicate.
pub(crate) fn mapped(
    select: &Selection,
    column: ColumnNumber,
) -> Option<super::types::ProjectedColumn> {
    if !select
        .values
        .iter()
        .all(|value| matches!(value, Scalar::Column(..)))
    {
        return None;
    }
    let Ok(index) = usize::try_from(u32::from(column)) else {
        return None;
    };
    select.values.get(index)?.projected_column()
}

item!(Select, SelectArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::SelectKernel for Owner
{
    /// Skip an empty product or execute the worker's bound candidate scan.
    fn select_rows<T>(
        &self,
        inputs: &[T],
        scan: impl FnOnce() -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault>
    where
        T: ryo_table::TableRead,
    {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                if inputs.iter().any(|reader| usize::from(reader.rows()) == 0) {
                    return Ok(());
                }
                scan()
            })
    }
}
