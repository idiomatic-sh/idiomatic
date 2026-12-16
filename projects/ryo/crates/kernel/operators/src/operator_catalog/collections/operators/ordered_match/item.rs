//! Catalog and execution behavior for the ordered-match operator.
use super::types::{FileScope, Input, Pairing};
use crate::kernels::concepts::ordered_match_kernel::interface::OrderedMatchKernelServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::concepts::ordered_pair::interface::OrderedPairServicePort as _;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::concepts::paired_columns::schema::{OutputShape, SidedOutput};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OrderedMatchArguments;
use instrumentation::Instruments as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;

/// The input steps read by this call, in written order.
fn inputs(arguments: &OrderedMatchArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &OrderedMatchArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    OutputShape::try_from(SidedOutput {
        inputs: shapes,
        output: &arguments.output,
    })
    .map(Shape::from)
}

item!(OrderedMatchItem, OrderedMatch, OrderedMatchArguments);

impl<'scan, Session> OrderedMatchKernelServicePort for Session
where
    Session: PairedColumnsServicePort<
            'scan,
            0,
            Right = <Session as PairedColumnsServicePort<'scan, 0>>::Left,
        >,
    Session::Matcher: OrderedMatchGroupsServicePort,
{
    type Arguments = OrderedMatchArguments;
    /// Consume later rows once per key in order.
    fn write_ordered_match(
        &mut self,
        arguments: &OrderedMatchArguments,
        left_shape: &Shape,
        right_shape: &Shape,
        dictionary: &Dictionary,
    ) -> Result<(), OperatorFault> {
        self.recorder()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                let mut pair = <Session::Matcher as OrderedMatchGroupsServicePort>::Pair::from((
                    self.matcher().group_policy(),
                    &mut *self,
                ));
                pair.pair_rows(
                    &Input {
                        shape: left_shape,
                        keys: &arguments.left_on,
                        order: &arguments.left_order,
                    },
                    &Input {
                        shape: right_shape,
                        keys: &arguments.right_on,
                        order: &arguments.right_order,
                    },
                    &arguments.output,
                    Pairing::Consume(dictionary),
                    FileScope::All,
                )
            })
    }
}
