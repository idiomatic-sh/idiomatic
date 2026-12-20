//! A writer binding must retain the observer supplied by the caller.
use super::interface::RowsOutputServicePort;
use super::interface::{OutputBindingServicePort, OutputPolicies};
use crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::collections::operators::base::types::BaseWriter;
use crate::operator_catalog::collections::operators::rows::types::RowsWriter;
use crate::operator_catalog::collections::operators::union::types::UnionWriter;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::test_tables::TestWriter;
use instrumentation::Instruments as _;
use instrumentation::recording::Recorder;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const POLICY: &str =
    "ryo_operators::operator_catalog::concepts::output_binding::service::output_policy";
const ROWS: &str = "ryo_operators::operator_catalog::collections::operators::rows::item::run";

#[test]
fn output_uses_the_supplied_observer() {
    let kit = Recorder::default();
    check(&super::factory::new(
        ScanRecorder {
            scope: "writer",
            events: kit.clone(),
        },
        BaseWriter::default(),
        RowsWriter::default(),
        UnionWriter::default(),
    ));
    assert_eq!(kit, Calls(POLICY, 3));
    assert_eq!(kit, Calls(ROWS, 1));
}

fn check<B, R, U>(
    service: &(
         impl OutputBindingServicePort<OutputPolicy = OutputPolicies<ScanRecorder, B, R, U>>
         + ObservationServicePort<Kit = ScanRecorder>
     ),
) {
    assert_eq!(service.operation_observer().scope, "writer");
    assert_eq!(service.output_policy().observer.scope, "writer");
    assert!(std::ptr::eq(
        std::ptr::from_ref(&service.output_policy().observer),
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
    <W::Rows as RowsOutputServicePort<_>>::Writer::from((service.output_policy(), &mut out))
        .write_rows(&[Box::new([19_u32.into()])]);
    assert_eq!(out.finish().rows_as_words(), [[19]]);
}

/// Reverse the encounter order of a one-column literal fixture.
#[derive(Clone)]
struct Reversed(Arc<AtomicUsize>);

struct ReverseRows<'a, W>(&'a ScanRecorder, &'a mut W, &'a AtomicUsize);

impl<B, U> RowsOutputServicePort<OutputPolicies<ScanRecorder, B, Self, U>> for Reversed {
    type Writer<'a, W>
        = ReverseRows<'a, W>
    where
        OutputPolicies<ScanRecorder, B, Self, U>: 'a,
        W: RowWriteServicePort + 'a;
}

impl<'a, B, U, W> From<(&'a OutputPolicies<ScanRecorder, B, Reversed, U>, &'a mut W)>
    for ReverseRows<'a, W>
{
    fn from(
        (selected, writer): (&'a OutputPolicies<ScanRecorder, B, Reversed, U>, &'a mut W),
    ) -> Self {
        Self(&selected.observer, writer, &selected.rows.0)
    }
}

impl<W: RowWriteServicePort> RowsKernelServicePort for ReverseRows<'_, W> {
    fn write_rows(self, rows: &[Box<[TextId]>]) {
        let _prior = self.2.fetch_add(1, Ordering::Relaxed);
        let _span = self.0.span("reverse.rows".into());
        for row in rows.iter().rev() {
            let [id] = row.as_ref() else {
                panic!("one symbol per row")
            };
            self.1.row(&[u64::from(u32::from(*id)).into()]);
        }
    }
}

#[test]
fn only_the_selected_literal_writer_receives_each_loan() {
    let events = Recorder::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let worker = super::factory::new(
        ScanRecorder {
            scope: "replacement",
            events: events.clone(),
        },
        BaseWriter::default(),
        Reversed(Arc::clone(&calls)),
        UnionWriter::default(),
    );
    check_replacement(&worker);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    assert_eq!(events, Calls("reverse.rows", 2));
    assert_eq!(events, Calls(POLICY, 2));
    assert_eq!(events, Calls(ROWS, 0));
}

fn check_replacement<B>(worker: &B)
where
    B: OutputBindingServicePort,
{
    let shape = Shape::from(vec![ShapeColumn {
        name: "symbol".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let mut out = TestWriter::new(&shape);
    for pair in [[13_u32, 17], [19, 23]] {
        let literals = pair.map(|id| Box::<[TextId]>::from([id.into()]));
        <B::Rows as RowsOutputServicePort<_>>::Writer::from((worker.output_policy(), &mut out))
            .write_rows(&literals);
    }
    assert_eq!(out.finish().rows_as_words(), [[17], [13], [23], [19]]);
}
