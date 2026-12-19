//! Reachability defaults for a project population.
use crate::cross_file::types::ProjectReach;
use rustc_hash::FxHashMap;
use ryo_operators::prepare::types::RuleOrdinal;
#[test]
fn project_population_defaults_unknown_rules_to_whole_project() {
    let mut reach = FxHashMap::default();
    let _prev = reach.insert(RuleOrdinal::from(1_u32), ProjectReach::PerFile);
    assert_eq!(
        ProjectReach::from((&reach, RuleOrdinal::from(1_u32))),
        ProjectReach::PerFile
    );
    assert_eq!(
        ProjectReach::from((&reach, RuleOrdinal::from(9_u32))),
        ProjectReach::WholeProject
    );
}
