//! Arguments of the axis operator.
use crate::operator_catalog::concepts::arguments::types::{Direction, ExistsMark, StepInputs};
use crate::operator_catalog::concepts::columns::service::append;
use crate::operator_catalog::constants::AXIS_RELATED;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::StepNumber;
use ryo_table::{CellKind, Shape, ShapeColumn};

/// `axis`: each start with the relatives the tree relation's direction reaches, kept to those of the
/// domain.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Copy)]
pub struct AxisArguments {
    /// The starts.
    pub from: StepNumber,
    /// The tree relation walked.
    pub relation: StepNumber,
    /// Which way.
    pub direction: Direction,
    /// The relatives admitted.
    pub domain: StepNumber,
    /// Whether an existence check suffices for this traversal.
    pub exists: ExistsMark,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &AxisArguments) -> StepInputs {
    StepInputs(vec![arguments.from, arguments.relation, arguments.domain])
}

/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(_: &AxisArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let [starts, _, _] = shapes else {
        return Err(OperatorFault::MissingInput);
    };
    Ok(append(
        starts,
        [ShapeColumn {
            name: String::from(<&str>::from(AXIS_RELATED)).into(),
            kind: CellKind::Node,
        }],
    ))
}

item!(Axis, AxisArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::AxisKernel for Owner
{
    /// Walk a nonempty source over the supplied domain or a native tree domain.
    fn run_axis<T>(
        &self,
        source: &impl ryo_table::TableRead,
        domain: Option<T>,
        walk: impl FnOnce(Option<T>) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault>
    where
        T: ryo_table::TableRead,
    {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                if usize::from(source.rows()) == 0
                    || domain
                        .as_ref()
                        .is_some_and(|rows| usize::from(rows.rows()) == 0)
                {
                    return Ok(());
                }
                walk(domain)
            })
    }
}
