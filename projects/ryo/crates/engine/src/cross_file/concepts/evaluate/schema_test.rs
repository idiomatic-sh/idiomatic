//! A missing population and an explicit refusal must remain distinct from file-only work.
use super::schema::ActiveProject;
use crate::cross_file::concepts::population::types::{CollectedPopulation, ProjectPopulationSlot};
use crate::scan::errors::FileRefusal;
use ryo_table::table::types::Count;
use std::sync::Arc;
#[test]
fn checked_slot_distinguishes_missing_refused_and_unneeded_populations() {
    let active: &[Arc<CollectedPopulation<()>>] = &[];
    assert!(matches!(
        ActiveProject::try_from((active, &ProjectPopulationSlot::None)),
        Ok(ActiveProject(None))
    ));
    assert!(matches!(
        ActiveProject::try_from((active, &ProjectPopulationSlot::Active(Count::from(0_usize)))),
        Err(FileRefusal::Project(_))
    ));
    assert!(matches!(
        ActiveProject::try_from((
            active,
            &ProjectPopulationSlot::Refused(FileRefusal::OverBudget)
        )),
        Err(FileRefusal::OverBudget)
    ));
}
