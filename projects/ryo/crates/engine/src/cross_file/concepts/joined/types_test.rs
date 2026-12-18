//! Unit tests for `PhaseInputs`, `PhaseResources`, and `PhaseRender` types.
use super::interface::JoinedServicePort;
use super::types::{PhaseInputs, PhaseResources};
use crate::scan::service_test::fake_store::Store;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_operators::file_resources::interface::FileResourcesServicePort as _;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as _;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::run::types::HeldRows;
use ryo_operators::run::types::RunPhase;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::types::FileColumns;
use std::sync::Arc;

use ryo_tree::trees::interface::TreesServicePort as _;

type TestStore = Store;

#[test]
fn phase_inputs_and_resources_expose_admitted_and_empty_render() {
    check_inputs(&super::factory::new(
        Arc::new(crate::scan::service_test::catalog(Off)),
        crate::cross_file::service_test::dictionaries(Off),
        Off,
    ));
}
fn check_inputs<J>(service: &J)
where
    J: JoinedServicePort,
{
    let facts = FxHashMap::default();
    let hosted = FxHashMap::default();
    let frontiers = FxHashMap::default();
    let trees = crate::scan::service_test::trees(Off);
    let empty_tree = FileColumns::default();
    let admitted = [CellWord::from(2_u64)];
    let inputs = PhaseInputs::<TestStore, _> {
        reader: trees.lookup(),
        admitted: &admitted,
        facts: &facts,
        hosted: &hosted,
        frontiers: &frontiers,
        empty_tree: &empty_tree,
    };
    let inputs = J::Inputs::from((service, inputs));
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
    let mut res = J::Resources::from((service, res));
    let _render = res.renderer();
}
