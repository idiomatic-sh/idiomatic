//! Worker dispatch must honor the caller's choice for every unary writer mode.
use super::interface::UnaryBindingServicePort;
use super::types::{UnaryContext, UnaryScratch, UnaryStep};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::execution_policies::service_test;
use crate::kernels::concepts::unary_dispatch::interface::UnaryDispatchServicePort;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, OperatorName, RenderSyntaxArguments};
use crate::run::types::NodeTable;
use crate::test_tables::TestTable;
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone)]
struct RefuseUnary(Arc<AtomicUsize>);

struct Refusal<W>(PhantomData<W>);
impl UnaryBindingServicePort for RefuseUnary {
    type Dispatch<'scan, Source, File, Writer>
        = Refusal<Writer>
    where
        Source: TableReadServicePort + 'scan,
        File: FileResourcesServicePort + 'scan,
        Writer: RowWriteServicePort + 'scan;
}

impl<'scan, Source, File, W>
    From<(
        &'scan RefuseUnary,
        &'scan Source,
        &'scan mut File,
        &'scan mut W,
        UnaryScratch<'scan>,
    )> for Refusal<W>
{
    fn from(
        (selection, _, _, _, _): (
            &'scan RefuseUnary,
            &'scan Source,
            &'scan mut File,
            &'scan mut W,
            UnaryScratch<'scan>,
        ),
    ) -> Self {
        assert_eq!(selection.0.fetch_add(1, Ordering::Relaxed), 0);
        Self(PhantomData)
    }
}

impl<W: RowWriteServicePort> UnaryDispatchServicePort for Refusal<W> {
    type Writer = W;
    fn render(self, _: &RenderSyntaxArguments, _: &Shape) -> Result<(), OperatorFault>
    where
        W: TableWriteServicePort,
    {
        Err(OperatorFault::WrongBinding)
    }
    fn columns(self, step: UnaryStep<'_>, _: &Shape) -> Result<(), OperatorFault>
    where
        W: TableWriteServicePort,
    {
        assert!(matches!(
            step.operation,
            OperatorCall::Extend(_) | OperatorCall::Order(_)
        ));
        Err(OperatorFault::WrongBinding)
    }
    fn rows(self, step: UnaryStep<'_>, _: &UnaryContext<'_>) -> Result<(), OperatorFault> {
        assert!(matches!(step.operation, OperatorCall::Project(_)));
        Err(OperatorFault::WrongBinding)
    }
}

fn run(
    kind: OperatorName,
    unary: impl UnaryBindingServicePort + Clone + Send + Sync,
) -> Result<NodeTable<TestTable>, OperatorFault> {
    service_test::configured(
        kind,
        4,
        crate::run::concepts::native_keyed::factory::new(Off),
        crate::kernels::concepts::axis::factory::new(Off),
        unary,
    )
}

#[test]
fn selected_unary_controls_lazy_columnar_reordered_and_rendered_output() {
    for kind in [
        OperatorName::Project,
        OperatorName::Extend,
        OperatorName::Order,
        OperatorName::RenderSyntax,
    ] {
        let native = super::factory::new(Off, ryo_symbols::factory::new(Off));
        let NodeTable::Materialized(table) = run(kind, native).unwrap() else {
            panic!("{kind:?} must emit all four source rows");
        };
        let rows = table.rows_as_words();
        assert_eq!(rows.len(), 4, "{kind:?}");
        if kind == OperatorName::Project {
            assert_eq!(rows, [[0, 0], [0, 1], [1, 2], [1, 3]]);
        } else {
            assert_eq!(
                rows.iter().map(|row| row[0]).collect::<Vec<_>>(),
                [0, 1, 2, 3]
            );
        }
        let calls = Arc::new(AtomicUsize::default());
        assert!(
            matches!(
                run(kind, RefuseUnary(Arc::clone(&calls))),
                Err(OperatorFault::WrongBinding)
            ),
            "{kind:?}"
        );
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}
