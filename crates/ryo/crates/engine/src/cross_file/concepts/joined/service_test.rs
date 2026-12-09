//! Unit tests for `PlanInputs`, `Resources`, `RenderRows`, and inventory table synthesis.

use super::service::{InventoryPresence, build_inventory_table};
use super::types::{PhaseInputs, PhaseRender, PhaseResources};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::FilePath;
use ryo_operators::{
    OperatorFault, PlanInputs as _, RenderContext, RenderOutcome, RenderRequest, RenderRows as _,
    Resources as _, RunPhase,
};
use ryo_relations::FileId;
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_symbols::{FrozenDictionary, TextId};
use ryo_table::{CellWord, Count, RowNumber, StoredRead as _, WorkerShare};
use ryo_tree::FileTree;
use std::collections::BTreeSet;

type TestStore = Store<ColumnPoolService<Off>, Off>;

#[test]
fn phase_inputs_reports_after_last_file_and_phase_render_reports_unsupported() {
    let facts = FxHashMap::default();
    let hosted = FxHashMap::default();
    let frontiers = FxHashMap::default();
    let empty_tree = FileTree::default();
    let admitted = [CellWord::from(0_u64)];
    let inputs = PhaseInputs::<TestStore> {
        admitted: &admitted,
        facts: &facts,
        hosted: &hosted,
        frontiers: &frontiers,
        empty_tree: &empty_tree,
    };
    assert!(
        matches!(inputs.phase(), RunPhase::AfterLastFile(subjects) if subjects.0.len() == 1_usize)
    );

    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let paths = [
        FilePath::from(String::new()),
        FilePath::from("a.txt".to_owned()),
    ];
    let mut resources = PhaseResources {
        symbols: &mut dict,
        paths: &paths,
        absent: TextId::from(5_u32),
    };
    // Empty path at a valid slot is valid for capture_path.
    let _ok = resources
        .capture_path(CellWord::from(0_u64))
        .expect("empty path at valid slot is ok");
    assert_eq!(
        resources.capture_path(CellWord::from(99_u64)).err(),
        Some(OperatorFault::UnboundCaptureFile)
    );
    assert_eq!(resources.absent_word(), TextId::from(5_u32));

    let mut renderer: PhaseRender = resources.renderer();
    let ctx = RenderContext::from("expr".to_owned());
    let reqs = [
        RenderRequest {
            node: ryo_table::Position::from(0_u32),
            context: &ctx,
        },
        RenderRequest {
            node: ryo_table::Position::from(1_u32),
            context: &ctx,
        },
    ];
    let mut outcomes = Vec::new();
    renderer
        .render(reqs.into_iter(), |outcome| {
            outcomes.push(outcome);
            Ok(())
        })
        .expect("render succeeds");
    assert_eq!(outcomes.len(), 2_usize);
    assert!(matches!(outcomes[0], RenderOutcome::Unsupported(_)));
    assert!(matches!(outcomes[1], RenderOutcome::Unsupported(_)));
}

#[test]
fn build_inventory_table_excludes_absent_and_refuses_all_excluded() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let mut missing = BTreeSet::new();
    let _ins = missing.insert(FileId::from(1_u32));

    let admitted = [
        FileId::from(0_u32),
        FileId::from(1_u32),
        FileId::from(2_u32),
    ];
    let table = build_inventory_table(
        &admitted,
        &missing,
        InventoryPresence::NonEmpty,
        &mut buffers,
    )
    .expect("ok");
    {
        let reader = ryo_operators::run::service::read(&mut buffers, &table);
        assert_eq!(usize::from(reader.rows()), 2_usize);
        assert_eq!(
            reader.cell(RowNumber::from(0_u32), ryo_table::ColumnNumber::from(0_u32)),
            CellWord::from(0_u64)
        );
        assert_eq!(
            reader.cell(RowNumber::from(1_u32), ryo_table::ColumnNumber::from(0_u32)),
            CellWord::from(2_u64)
        );
    }
    ryo_operators::run::service::release(&mut buffers, table);

    let err = build_inventory_table(
        &[],
        &BTreeSet::new(),
        InventoryPresence::NonEmpty,
        &mut buffers,
    )
    .expect_err("must refuse");
    assert!(err.to_string().contains("all file partitions excluded"));
}
