//! Clause extraction and cache reuse on repeated requests.
use crate::scan::service_test as wiring;
use crate::screen::concepts::clauses::types::{
    ClauseList, ClauseSpelling, InsertionState, RawClause,
};
use crate::screen::concepts::compile::types::ClauseCollectionInput;
use crate::screen::concepts::rule_clauses::interface::{
    RuleClauseDeriveServicePort as _, RuleClausesServicePort,
};
use crate::screen::types::{ScreenRequirements, ScreenTarget};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_table::table::types::NameText;
use std::collections::BTreeSet;
use std::sync::Arc;

struct NoWords;
impl SourceWordsServicePort for NoWords {
    fn classify(&self, _texts: &[NameText<'_>], _out: &mut [WordForm]) {}
}

#[test]
fn requirements_follow_the_configured_catalog() {
    check(&super::super::super::factory::new(
        wiring::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    ));
}
fn check<S>(service: &S)
where
    S: RuleClausesServicePort,
{
    let (plan, symbols, node, _) = super::super::build_clause_extraction_plan();
    let offers = FxHashMap::default();
    let context = ClauseCollectionInput {
        plan: &plan,
        symbols: &symbols,
        offers: &offers,
        word_columns: &[],
    };
    let expected = ClauseList {
        items: vec![RawClause(Arc::new(BTreeSet::from([ClauseSpelling(
            "eval".into(),
        )])))],
    };
    assert_eq!(
        service
            .collect_rule_clauses(
                context,
                node,
                &mut FxHashMap::default(),
                &mut FxHashSet::default()
            )
            .words,
        expected
    );
    let (programs, _, _, _) = crate::screen::service_test::parity_programs();
    let cache = ScreenRequirements::for_programs(&programs);
    let rule = RuleOrdinal::from(0_u32);
    let clauses = S::Clauses::from((service, &NoWords));
    assert_eq!(
        clauses
            .cached_rule_requirements(&cache, &programs, rule, ScreenTarget::Unclaimed)
            .inserted,
        InsertionState::Inserted
    );
    assert_eq!(
        clauses
            .cached_rule_requirements(&cache, &programs, rule, ScreenTarget::Unclaimed)
            .inserted,
        InsertionState::Reused
    );
}
