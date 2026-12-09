//! Unit tests for `PhaseInputs`, `PhaseResources`, and `PhaseRender` types.

use super::types::{PhaseInputs, PhaseRender, PhaseResources};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::FilePath;
use ryo_operators::{FrontierPlace, InputNumber, RuleOrdinal};
use ryo_store::{ColumnPoolService, Store};
use ryo_symbols::{FrozenDictionary, TextId};
use ryo_table::CellWord;
use ryo_tree::FileTree;

type TestStore = Store<ColumnPoolService<Off>, Off>;

#[test]
fn phase_inputs_and_resources_expose_admitted_and_empty_render() {
    let facts = FxHashMap::default();
    let hosted = FxHashMap::default();
    let frontiers = FxHashMap::default();
    let empty_tree = FileTree::default();
    let admitted = [CellWord::from(2_u64)];
    let inputs = PhaseInputs::<TestStore> {
        admitted: &admitted,
        facts: &facts,
        hosted: &hosted,
        frontiers: &frontiers,
        empty_tree: &empty_tree,
    };
    assert_eq!(inputs.admitted_subjects().0.len(), 1_usize);
    assert!(
        inputs
            .frontier_table(FrontierPlace {
                rule: RuleOrdinal::from(0_u32),
                input: InputNumber::from(0_usize),
            })
            .is_none()
    );

    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let paths = [FilePath::from("a.txt".to_owned())];
    let res = PhaseResources {
        symbols: &mut dict,
        paths: &paths,
        absent: TextId::from(0_u32),
    };
    assert_eq!(res.paths.len(), 1_usize);
    let render = PhaseRender;
    let _dbg = format!("{render:?}");
}
