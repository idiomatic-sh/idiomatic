//! The historical file-three fixture using the worker's physical native table reader.
use super::super::interface::OperatorsItem as _;
use crate::cases::Recipe;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort as _;
use crate::operator_catalog::concepts::output_binding::interface_test as outputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;
use crate::prepare::types::PlanInput;
use crate::prepare::types::TreeForm;
use crate::prepare::types::TreeInput;
use crate::run::types::NativeExtent;
use crate::run::types::TextCarriage;
use crate::run::types::{FileBuffers, NodeTable, Publication, TableHandle};
use crate::test_tables::{Store, TestTable};
use crate::test_worker;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::{FactForm, Relation};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use std::cell::OnceCell;

const SOURCE: &str = "crates/ryo/crates/operators/src/domain/tree_cells/service_test.rs";

/// Materialize the two-token file supplied to the original cell reader.
fn read_ab(form: TreeForm, projection: &[ColumnNumber]) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let types = match form {
        TreeForm::Elements => [
            CellKind::Node,
            CellKind::Symbol,
            CellKind::Symbol,
            CellKind::File,
            CellKind::Span,
        ],
        TreeForm::Edges => [
            CellKind::Node,
            CellKind::Node,
            CellKind::Number,
            CellKind::Symbol,
            CellKind::File,
        ],
        TreeForm::Places | TreeForm::TokenLinks => return Err(OperatorFault::WrongOperation),
    };
    let width = if projection.is_empty() {
        types.len()
    } else {
        projection.len()
    };
    let shape = Shape::from(
        types
            .iter()
            .take(width)
            .enumerate()
            .map(|(index, &kind)| ShapeColumn {
                name: index.to_string().into(),
                kind,
            })
            .collect::<Vec<_>>(),
    );
    let source = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: match form {
            TreeForm::Edges => Relation::SyntaxChild,
            TreeForm::Elements | TreeForm::Places | TreeForm::TokenLinks => Relation::SyntaxTree,
        },
        slot: 0.into(),
        form,
        columns: projection,
    });
    let mut work = test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&OperatorCall::Base(0.into()), &[source])],
        &[shape],
        vec![],
        Off,
    )?;
    work.context.bytes = b"ab".to_vec();
    work.input.file = 3.into();
    work.input.extent = NativeExtent::Own;
    let mut atom =
        |bytes: &[u8]| CellWord::from(u64::from(u32::from(work.context.intern_word(bytes.into()))));
    let _a = atom(b"a");
    let _b = atom(b"b");
    let file = atom(b"file");
    let token_kind = atom(b"word");
    let other = atom(b"other");
    let empty = atom(b"");
    work.input.grammar_kinds = TestTable::vocabulary([empty, file, token_kind, other]);
    work.input.text_policy = vec![
        TextCarriage::Omitted,
        TextCarriage::Omitted,
        TextCarriage::Carries,
        TextCarriage::Carries,
    ];
    let writer = work.input.tree.writer(2.into());
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.token(2.into(), 0.into(), 0.into(), 1.into());
    writer.token(3.into(), 0.into(), 1.into(), 2.into());
    writer.leave_node(2.into());
    let _root = writer.finished();
    let NodeTable::Materialized(result) = test_worker::execute(&mut work)? else {
        return Err(OperatorFault::NotRun);
    };
    Ok(result.rows_as_words())
}

#[test]
fn domain_tree_cells_service_test_succeeds() {
    // Build 139 encodes a node's position within this file, with file 3 in its own column.
    let elements = read_ab(TreeForm::Elements, &[]).unwrap();
    crate::cases::check(
        SOURCE,
        "an_element_row_is_the_node_kind_text_file_and_span",
        &Some(&vec![2, 4, 1, 3, (1_u64 << 32_i32) | 2]),
        &elements.get(2),
    );
    // Missing field names use the dictionary's empty spelling (ID 5 here).
    let edges = read_ab(TreeForm::Edges, &[]).unwrap();
    crate::cases::check(
        SOURCE,
        "an_edge_row_is_the_parent_child_place_role_and_file",
        &Some(&vec![0, 2, 1, 5, 3]),
        &edges.get(1),
    );
    crate::cases::check(
        SOURCE,
        "a_column_past_the_row_is_the_lowered_flag",
        &Err(OperatorFault::ShapeMismatch),
        &read_ab(TreeForm::Elements, &[5.into()]),
    );
    let catalog_reader = crate::run_factory::relation_catalog(Off);
    let node_tables = [
        Relation::SyntaxTree,
        Relation::SyntaxChild,
        Relation::Function,
    ]
    .map(|relation| matches!(catalog_reader.fact_form(relation), FactForm::NodeTable(_)));
    crate::cases::check(
        SOURCE,
        "only_the_tree_relations_have_a_form",
        &[true, true, false],
        &node_tables,
    );
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(Base, super::factory::new),
        OperatorName::Base,
        &[],
        crate::test_operations::schema(),
        Recipe::Read,
    );
}

#[test]
fn base_binding_rejects_multiple_relation_schemas() {
    let relation = 0.into();
    let item = super::factory::new(&relation);
    let input = crate::test_operations::schema();
    assert_eq!(
        item.prepare(&[&input, &input]).unwrap_err(),
        OperatorFault::ShapeMismatch
    );
}

#[test]
fn base_ownership_depends_on_temporary_growth_before_row_count() {
    let kit = Recorder::default();
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), kit.clone());
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let shape = crate::test_operations::schema();
    let empty = TestTable::from_rows(&shape, &[]);
    let rows = TestTable::from_rows(&shape, &[&[7; 10]]);
    buffers.scratch.temporaries.push(empty.clone());
    let mark = 1_usize.into();
    assert!(matches!(
        outputs::base(&worker, &mut buffers).finish_base(OnceCell::new(), 1_usize.into(), mark),
        Err(OperatorFault::NotRun)
    ));
    assert_eq!(buffers.scratch.temporaries.len(), 1);
    buffers.scratch.temporaries.push(empty.clone());
    assert!(matches!(
        outputs::base(&worker, &mut buffers).finish_base(
            OnceCell::from(empty.clone()),
            0_usize.into(),
            mark
        ),
        Ok(Publication(NodeTable::Empty))
    ));
    assert_eq!(buffers.scratch.temporaries.len(), 1);
    assert!(matches!(
        outputs::base(&worker, &mut buffers).finish_base(
            OnceCell::from(empty),
            0_usize.into(),
            mark
        ),
        Ok(Publication(NodeTable::Empty))
    ));
    assert!(matches!(
        outputs::base(&worker, &mut buffers).finish_base(OnceCell::from(rows.clone()), 1_usize.into(), mark),
        Ok(Publication(NodeTable::Materialized(TableHandle::Lent(table)))) if table.rows_as_words() == [[7; 10]]
    ));
    buffers.scratch.temporaries.push(rows.clone());
    assert!(matches!(
        outputs::base(&worker, &mut buffers).finish_base(OnceCell::from(rows), 1_usize.into(), mark),
        Ok(Publication(NodeTable::Materialized(TableHandle::Owned(table)))) if table.rows_as_words() == [[7; 10]]
    ));
    assert_eq!(buffers.scratch.temporaries.len(), 1);
    let snapshot = kit.snapshot().expect("all publication spans closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::operator_catalog::collections::operators::base::item::run"].calls,
        5
    );
}
