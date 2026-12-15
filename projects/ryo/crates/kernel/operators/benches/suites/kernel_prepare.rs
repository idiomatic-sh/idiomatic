//! Check the selected kernel's projection shape against original output names.
use crate::fixtures;
use crate::fixtures::Oracle;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_table::table::schema::Shape;

/// Replay a projection through the worker's replacement route.
pub(crate) struct ReplacementReplay;

impl<K: KernelPrepareServicePort + 'static> ReplayCase<RecordingKit, K> for ReplacementReplay {
    const OPERATION: OperationId = OperationId::new("kernel_prepare.shape");
    type Prepared = (K, OperatorCall, Shape);
    type Expected = Oracle;
    type Output<'a> = Result<Shape, OperatorFault>;

    fn prepare(
        capture: &Capture,
        kit: K,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(
            capture,
            true,
            <Self as ReplayCase<RecordingKit, K>>::OPERATION,
        )?;
        let [source] = data.shapes.try_into().map_err(|shapes: Vec<Shape>| {
            ReplayError::new(format!(
                "expected one projection source, got {}",
                shapes.len()
            ))
        })?;
        Ok(Preparation {
            prepared: (kit, data.call, source),
            expected: data.oracle,
        })
    }

    fn run((service, call, source): &mut Self::Prepared) -> Self::Output<'_> {
        service.shape_of(call, &[source])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify_shape(expected, actual, checks);
    }
}
