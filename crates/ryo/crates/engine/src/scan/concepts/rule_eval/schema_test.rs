//! Unit tests for `locate_answer_row`.

use super::schema::locate_answer_row;
use crate::scan::types::FileBytes;
use instrumentation::Off;
use ryo_store::{ColumnPoolService, Stores};
use ryo_table::{
    CellKind, CellWord, ColumnName, Count, RowCount, RowNumber, Shape, ShapeColumn,
    TableWrite as _, WorkerShare,
};
use ryo_tree::{FileTree, Line, LineColumn, LocateService, TreeWrite as _};

#[test]
fn locate_answer_row_resolves_span_and_node_columns() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("span".to_owned()),
            kind: CellKind::Span,
        },
        ShapeColumn {
            name: ColumnName::from("node".to_owned()),
            kind: CellKind::Node,
        },
    ]);
    let prepared = ryo_operators::run::service::prepare(&mut buffers, &shape);
    let mut writer =
        ryo_operators::run::service::write(&mut buffers, &prepared, RowCount::from(1_usize));
    writer.row(&[
        CellWord::from((2_u64 << 32_u32) | 4_u64),
        CellWord::from(0_u64),
    ]);
    let table = writer.finish();
    let mut tree = FileTree::default();
    {
        let mut sink = ryo_tree::tree_write::service::writer(&mut tree, Count::from(4_usize));
        sink.enter_node(1_u16.into(), 0_u16.into(), 0_u32.into());
        sink.leave_node(4_u32.into());
        let _fin = ryo_tree::tree_write::service::finished(&mut sink);
    }
    let mut locator = LocateService::new(Off);
    let place = locate_answer_row(
        &mut buffers,
        &table,
        &shape,
        RowNumber::from(0_u32),
        &tree,
        FileBytes::from(&b"a\nbc"[..]),
        &mut locator,
    );
    assert_eq!(place.line, Line::from(2_u32));
    assert_eq!(place.column, LineColumn::from(1_u32));
}

#[test]
fn build_incomplete_reads_matches_exact_catalog_relation_and_syntax_tree() {
    use super::schema::build_incomplete_reads;
    use crate::scan::concepts::completeness::types::IncompleteScope;
    use crate::scan::concepts::outcomes::types::PartialRead;
    use crate::scan::errors::PartialCause;
    use ryo_operators::{
        AntijoinArguments, CompareService, KernelsService, LogicalNode, OperatorCall, PlanInput,
        PlanInputList, Prepare as _, PrepareService, RelationInput, StepScope,
    };
    use ryo_relations::{Catalog as _, CatalogService, FileId, Missing};
    use ryo_symbols::FrozenDictionary;
    use ryo_tree::Presence;

    let [rel_left, rel_right, ..] = *CatalogService.all() else {
        panic!("expected at least two catalog relations");
    };
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let mut logical = ryo_operators::prepare::service::logical_program();
    let in_l = PlanInput::Catalog {
        input: RelationInput::from(0_u32),
        relation: rel_left,
        slot: CatalogService.number_of(rel_left),
    };
    let in_r = PlanInput::Catalog {
        input: RelationInput::from(1_u32),
        relation: rel_right,
        slot: CatalogService.number_of(rel_right),
    };
    ryo_operators::prepare::service::input(&mut logical, in_l, shape.clone());
    ryo_operators::prepare::service::input(&mut logical, in_r, shape);
    let left_call = OperatorCall::Base(RelationInput::from(0_u32));
    let right_call = OperatorCall::Base(RelationInput::from(1_u32));
    let left_arr = [in_l];
    let right_arr = [in_r];
    let left = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &left_call,
            inputs: PlanInputList(&left_arr),
            scope: StepScope::PerFile,
        },
    );
    let right = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &right_call,
            inputs: PlanInputList(&right_arr),
            scope: StepScope::PerFile,
        },
    );
    let anti_call = OperatorCall::Antijoin(AntijoinArguments {
        left: 0_usize.into(),
        right: 1_usize.into(),
        left_on: vec![ColumnName::from("file".to_owned())],
        right_on: vec![ColumnName::from("file".to_owned())],
    });
    let anti_in = [PlanInput::Node(left), PlanInput::Node(right)];
    let anti = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &anti_call,
            inputs: PlanInputList(&anti_in),
            scope: StepScope::PerFile,
        },
    );
    let kernels = KernelsService::new(CompareService::new(Off), Off);
    let prepare = PrepareService::new(kernels, Off);
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");

    let file = FileId::from(4_u32);
    let partials = [PartialRead::catalog(
        rel_right,
        PartialCause::from("partial right".to_owned()),
        Missing::Any,
    )];
    let built = build_incomplete_reads(
        &plan,
        anti,
        &CatalogService,
        file,
        Presence::Absent,
        &partials,
    );
    assert_eq!(built.len(), 1_usize);
    assert_eq!(built[0].input, right);
    assert_ne!(built[0].input, left);
    assert_eq!(built[0].scope, IncompleteScope::File(file));
}
