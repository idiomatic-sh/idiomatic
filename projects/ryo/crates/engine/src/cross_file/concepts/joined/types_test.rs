//! Unit tests for `PhaseInputs`, `PhaseResources`, and `PhaseRender` types.
use super::types::{PhaseInputs, PhaseRender, PhaseResources};
use crate::scan::service_test::fake_store::Store;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_operators::PlanInputs as _;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::run::types::HeldRows;
use ryo_operators::run::types::RunPhase;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::trees::interface::TreesServicePort as _;

type TestStore = Store;

#[test]
fn phase_inputs_and_resources_expose_admitted_and_empty_render() {
    let facts = FxHashMap::default();
    let hosted = FxHashMap::default();
    let frontiers = FxHashMap::default();
    let empty_tree = crate::scan::service_test::fake_store::trees(Off).empty();
    let admitted = [CellWord::from(2_u64)];
    let inputs = PhaseInputs::<TestStore, _> {
        reader: TreeReadServicePort::lookup(&empty_tree),
        admitted: &admitted,
        facts: &facts,
        hosted: &hosted,
        frontiers: &frontiers,
        empty_tree: empty_tree.as_ref(),
    };
    assert!(matches!(inputs.phase(), RunPhase::AfterLastFile(subjects) if subjects.0 == admitted));
    assert!(matches!(
        inputs.frontier(FrontierPlace {
            rule: RuleOrdinal::from(0_u32),
            input: InputNumber::from(0_usize)
        }),
        HeldRows::Withheld(_)
    ));
    let mut dict =
        crate::cross_file::service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let paths = [FilePath::from("a.txt".to_owned())];
    let res = PhaseResources {
        dictionaries: &crate::cross_file::service_test::dictionaries(Off),
        symbols: &mut dict,
        base_paths: &paths,
        extra_paths: &[],
        absent: TextId::from(0_u32),
    };
    assert_eq!(res.base_paths.len(), 1_usize);
    let render = PhaseRender;
    let _dbg = format!("{render:?}");
}
