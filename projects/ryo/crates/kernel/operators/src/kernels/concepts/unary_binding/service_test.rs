//! Worker dispatch must honor the caller's choice for every unary writer mode.
use super::interface::{UnaryBindingServicePort, UnaryDispatchServicePort};
use super::types::{UnaryContext, UnaryScratch, UnaryStep};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::execution_policies::service_test::configured;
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

#[derive(Clone)]
struct RefuseUnary;

struct Refusal<W>(PhantomData<W>);

impl UnaryBindingServicePort for RefuseUnary {
    fn unary<'scan, Source, File, Writer>(
        &'scan self,
        _: &'scan Source,
        _: &'scan mut File,
        _: &'scan mut Writer,
        _: UnaryScratch<'scan>,
    ) -> impl UnaryDispatchServicePort<Writer = Writer> + 'scan
    where
        Source: TableReadServicePort,
        File: FileResourcesServicePort,
        Writer: RowWriteServicePort,
    {
        Refusal(PhantomData)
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
            step.as_ref(),
            OperatorCall::Extend(_) | OperatorCall::Order(_)
        ));
        Err(OperatorFault::WrongBinding)
    }
    fn rows(self, step: UnaryStep<'_>, _: &UnaryContext<'_>) -> Result<(), OperatorFault> {
        assert!(matches!(step.as_ref(), OperatorCall::Project(_)));
        Err(OperatorFault::WrongBinding)
    }
}

fn run(
    kind: OperatorName,
    unary: impl UnaryBindingServicePort + Clone + Send + Sync,
) -> Result<NodeTable<TestTable>, OperatorFault> {
    configured(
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
        let ordinary = run(kind, native);
        assert!(
            matches!(ordinary, Ok(NodeTable::Materialized(_))),
            "{kind:?}: {ordinary:?}"
        );
        assert!(
            matches!(run(kind, RefuseUnary), Err(OperatorFault::WrongBinding)),
            "{kind:?}"
        );
    }
}
