//! Public load behavior.
use crate::fixtures;
use instrumentation::Off;
use ryo_programs::load::errors::RuleRefusal;
use ryo_programs::load::types::ProgramCutView;
use ryo_programs::load::types::ProgramPlanView;

#[test]
fn preserves_the_exact_refusal() {
    let loaded = fixtures::load(&fixtures::loader(Off));
    assert_eq!(loaded.refused.len(), 1);
    assert_eq!(loaded.refused[0].rule, 1_u32.into());
    assert!(matches!(
        loaded.refused[0].refusal,
        RuleRefusal::Plan(ryo_plan::lower::errors::PlanError::MissingEmit)
    ));
    assert!(matches!(
        ProgramCutView::from((&loaded.programs, 0_u32.into()))
            .0
            .expect("recorded program metadata"),
        &ryo_plan::partition::types::RuleCut::FileLocal
    ));
    assert!(matches!(
        ProgramPlanView::from((&loaded.programs, 99_u32.into())).0,
        Err(RuleRefusal::MissingRecord)
    ));
    assert!(matches!(
        ProgramPlanView::from((&loaded.programs, 1_u32.into())).0,
        Err(RuleRefusal::Plan(
            ryo_plan::lower::errors::PlanError::MissingEmit
        ))
    ));
}
