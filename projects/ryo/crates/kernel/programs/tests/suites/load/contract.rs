//! Public load behavior.
use crate::fixtures;
use instrumentation::Off;
use ryo_programs::load::types::ProgramCutView;

#[test]
fn preserves_the_exact_refusal() {
    let loaded = fixtures::load(&fixtures::loader(Off));
    assert_eq!(loaded.refused.len(), 1);
    assert_eq!(loaded.refused[0].rule, 1_u32.into());
    assert!(matches!(
        loaded.refused[0].refusal,
        ryo_programs::load::errors::RuleRefusal::Plan(
            ryo_plan::lower::errors::PlanError::MissingEmit
        )
    ));
    assert!(matches!(
        ProgramCutView::from((&loaded.programs, 0_u32.into())).0,
        &ryo_plan::partition::types::RuleCut::FileLocal
    ));
}
