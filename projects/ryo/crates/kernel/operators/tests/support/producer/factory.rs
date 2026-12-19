//! Prepare a projection with repeated keys and distinct source rows.
use crate::run_factory::{self, Work};
use crate::tables::{Store, TestTable};
use instrumentation::{Instruments, Off};
use ryo_operators::operator_catalog::types::{OperatorCall, ProjectArguments};
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::run::interface::RunServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;

/// Feed the projection either directly or through a demanded producer.
pub(super) fn new(
    kit: impl Instruments,
    rows: usize,
    recursive: bool,
) -> Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>> {
    let shape = Shape::from(
        ["id", "key"]
            .map(|name| ShapeColumn {
                name: name.to_owned().into(),
                kind: CellKind::Node,
            })
            .to_vec(),
    );
    let source = (0..rows)
        .map(|id| [u64::try_from(id).unwrap(), [7, 4, 7, 6][id % 4]])
        .collect::<Vec<_>>();
    let table = TestTable::from_rows(
        &shape,
        &source.iter().map(<[u64; 2]>::as_slice).collect::<Vec<_>>(),
    );
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["key".to_owned().into()],
    });
    let relation = [PlanInput::Relation(0.into())];
    let upstream = [PlanInput::Node(0.into())];
    let steps = [
        (&project, relation.as_slice()),
        (&project, upstream.as_slice()),
    ];
    run_factory::restore_graph(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &steps[..=usize::from(recursive)],
        &[shape],
        vec![table],
        kit,
    )
    .expect("prepare projection")
}
