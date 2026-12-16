//! A writer binding must retain the observer supplied by the caller.
use super::interface::OutputBindingServicePort;
use crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort as _;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::test_tables::TestWriter;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;

const POLICY: &str =
    "ryo_operators::operator_catalog::concepts::output_binding::service::output_policy";
const ROWS: &str = "ryo_operators::operator_catalog::collections::operators::rows::item::run";

#[test]
fn output_uses_the_supplied_observer() {
    let kit = Recorder::default();
    check(&super::factory::new(ScanRecorder {
        scope: "writer",
        events: kit.clone(),
    }));
    assert_eq!(kit, Calls(POLICY, 3));
    assert_eq!(kit, Calls(ROWS, 1));
}

fn check(
    service: &(
         impl OutputBindingServicePort<OutputPolicy = ScanRecorder>
         + ObservationServicePort<Kit = ScanRecorder>
     ),
) {
    assert_eq!(service.operation_observer().scope, "writer");
    assert_eq!(service.output_policy().scope, "writer");
    assert!(std::ptr::eq(
        service.output_policy(),
        service.operation_observer()
    ));
    assert_eq!(service.operation_observer().events, Calls(ROWS, 0));
    write_literal(service);
    assert_eq!(service.operation_observer().events, Calls(ROWS, 1));
}

fn write_literal<W>(service: &W)
where
    W: OutputBindingServicePort,
{
    let shape = Shape::from(vec![ShapeColumn {
        name: "symbol".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let mut out = TestWriter::new(&shape);
    W::Rows::from((service.output_policy(), &mut out)).write_rows(&[Box::new([19_u32.into()])]);
    assert_eq!(out.finish().rows_as_words(), [[19]]);
}
