//! Unit tests for `PhaseInputs`, `PhaseResources`, and `PhaseRender` types.

use super::types::{PhaseInputs, PhaseRender, PhaseResources};
use crate::scan::service_test::fake_store::Store;
use rustc_hash::FxHashMap;
use ryo_language::FilePath;
use ryo_operators::{FrontierPlace, InputNumber, RuleOrdinal};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextId;

use ryo_table::table::types::CellWord;
use ryo_tree::trees::interface::TreesServicePort as _;

type TestStore = Store;

#[test]
fn phase_inputs_and_resources_expose_admitted_and_empty_render() {
    let facts = FxHashMap::default();
    let hosted = FxHashMap::default();
    let frontiers = FxHashMap::default();
    let empty_tree = crate::scan::service_test::fake_store::trees(instrumentation::Off).empty();
    let admitted = [CellWord::from(2_u64)];
    let inputs = PhaseInputs::<TestStore, _> {
        reader: ryo_tree::tree_read::interface::TreeReadServicePort::lookup(&empty_tree),
        admitted: &admitted,
        facts: &facts,
        hosted: &hosted,
        frontiers: &frontiers,
        empty_tree: empty_tree.as_ref(),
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

    let mut dict =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let paths = [FilePath::from("a.txt".to_owned())];
    let res = PhaseResources {
        dictionaries: &ryo_symbols::factory::new(instrumentation::Off),
        symbols: &mut dict,
        base_paths: &paths,
        extra_paths: &[],
        absent: TextId::from(0_u32),
    };
    assert_eq!(res.base_paths.len(), 1_usize);
    let render = PhaseRender;
    let _dbg = format!("{render:?}");
}
