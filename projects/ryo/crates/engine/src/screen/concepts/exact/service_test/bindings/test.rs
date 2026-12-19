//! Derive requirements twice and verify new entries are charged only once.
use crate::scan::service_test as wiring;
use crate::screen::concepts::clauses::types::ClauseBinding;
use crate::screen::concepts::exact::interface::{
    BindingRequirementsServicePort as _, ExactServicePort,
};
use crate::screen::types::{ScreenRequirements, ScreenTarget};
use instrumentation::Off;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_programs::bind::types::BoundBindingsView;
use ryo_table::table::types::{Count, NameText};

struct NoWords;
impl SourceWordsServicePort for NoWords {
    fn classify(&self, _texts: &[NameText<'_>], _out: &mut [WordForm]) {}
}

#[test]
fn derive_caches_one_requirement_per_admitted_rule() {
    check(&super::super::super::factory::new(
        wiring::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    ));
}
fn check<S>(service: &S)
where
    S: ExactServicePort,
{
    let (programs, bound, _, _) = crate::screen::service_test::parity_programs();
    let rule = RuleOrdinal::from(0_u32);
    let binding = *BoundBindingsView::from((&bound, rule))
        .0
        .first()
        .expect("bound first rule");
    let admitted = [ClauseBinding { rule, binding }];
    let cache = ScreenRequirements::for_programs(&programs);
    let req = S::Requirements::from((service, &NoWords));
    assert_eq!(
        req.derive_binding_requirements(
            &programs,
            &cache,
            &bound,
            &admitted,
            ScreenTarget::Unclaimed
        )
        .insertions,
        Count::from(1_usize)
    );
    let reused = req.derive_binding_requirements(
        &programs,
        &cache,
        &bound,
        &admitted,
        ScreenTarget::Unclaimed,
    );
    assert_eq!(reused.insertions, Count::from(0_usize));
    assert_eq!(reused.entries.len(), 1_usize);
    assert_eq!(reused.entries.first().map(|row| row.binding), Some(binding));
}
