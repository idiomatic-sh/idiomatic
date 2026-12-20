//! Clause extraction and cache reuse on repeated requests.
use crate::scan::service_test as wiring;
use crate::screen::concepts::clauses::types::{
    ClauseList, ClauseSpelling, InsertionState, RawClause,
};
use crate::screen::concepts::compile::types::ClauseCollectionInput;
use crate::screen::concepts::rule_clauses::interface::{
    RuleClauseDeriveServicePort as _, RuleClausesServicePort,
};
use crate::screen::types::{
    Availability, Numbering, Offered, RelationOffer, ScreenLanguage, ScreenRequirements,
    ScreenTarget,
};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::{
    CatalogField, Column, ColumnKeyness, ColumnLookup, Expansions, FactForm, NameRef, NodeExtent,
    Relation, RelationLookup, RowScope, SourceLookup, TreeCoverage, TreeReading,
};
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::description::types::HostKind;
use ryo_relations::form::interface::FormServicePort;
use ryo_relations::row_writer::interface::RowWriterServicePort;
use ryo_relations::terms::interface::TermsServicePort;
use ryo_table::table::types::{CellKind, Count, NameText};
use ryo_tree::tree_read::types::Presence;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};

struct NoWords;
impl SourceWordsServicePort for NoWords {
    fn classify(&self, _texts: &[NameText<'_>], _out: &mut [WordForm]) {}
}

struct AcceptTargetFn;
impl SourceWordsServicePort for AcceptTargetFn {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            let name: &str = (*text).into();
            *slot = if name == "target_fn" {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}

struct DenyTargetFn;
impl SourceWordsServicePort for DenyTargetFn {
    fn classify(&self, _texts: &[NameText<'_>], out: &mut [WordForm]) {
        out.fill(WordForm::NotIdentifier);
    }
}

struct PolicyClassifier {
    allow_target_fn: bool,
}
impl SourceWordsServicePort for PolicyClassifier {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            let name: &str = (*text).into();
            *slot = if self.allow_target_fn && name == "target_fn" {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}

struct CountingCatalog<C> {
    inner: C,
    tree_coverage_calls: Arc<AtomicUsize>,
}

impl<C: CatalogServicePort + Send + Sync> CatalogServicePort for CountingCatalog<C> {
    fn cells(&self) -> impl CellsServicePort + Clone + Send + Sync + use<C> {
        self.inner.cells()
    }
    fn row_writer(&self) -> impl RowWriterServicePort + Clone + Send + Sync + use<C> {
        self.inner.row_writer()
    }
    fn form(&self) -> impl FormServicePort + Clone + Send + Sync + use<C> {
        self.inner.form()
    }
    fn all(&self) -> &'static [Relation] {
        self.inner.all()
    }
    fn name(&self, relation: Relation) -> NameRef<'static> {
        self.inner.name(relation)
    }
    fn relation_named(&self, text: NameRef<'_>) -> RelationLookup {
        self.inner.relation_named(text)
    }
    fn relation_of(&self, column: Column) -> Relation {
        self.inner.relation_of(column)
    }
    fn number_of(&self, relation: Relation) -> Count {
        self.inner.number_of(relation)
    }
    fn columns(&self, relation: Relation) -> &'static [Column] {
        self.inner.columns(relation)
    }
    fn column_name(&self, column: Column) -> NameRef<'static> {
        self.inner.column_name(column)
    }
    fn column_named(&self, relation: Relation, text: NameRef<'_>) -> ColumnLookup {
        self.inner.column_named(relation, text)
    }
    fn kind(&self, column: Column) -> CellKind {
        self.inner.kind(column)
    }
    fn kinds(&self, relation: Relation) -> &'static [CellKind] {
        self.inner.kinds(relation)
    }
    fn scope_of(&self, relation: Relation) -> RowScope {
        self.inner.scope_of(relation)
    }
    fn fact_form(&self, relation: Relation) -> FactForm {
        self.inner.fact_form(relation)
    }
    fn key_columns(&self, relation: Relation) -> &'static [Column] {
        self.inner.key_columns(relation)
    }
    fn is_key(&self, column: Column) -> ColumnKeyness {
        self.inner.is_key(column)
    }
    fn effective_extent(&self, extent: NodeExtent, expansions: Expansions) -> NodeExtent {
        self.inner.effective_extent(extent, expansions)
    }
    fn covers_own_tree_for(&self, relation: Relation, expansions: Expansions) -> TreeCoverage {
        let _prev = self
            .tree_coverage_calls
            .fetch_add(1_usize, Ordering::Relaxed);
        self.inner.covers_own_tree_for(relation, expansions)
    }
    fn tree_reading(&self, relation: Relation) -> TreeReading {
        self.inner.tree_reading(relation)
    }
    fn host_cell_kind(&self, kind: HostKind) -> CellKind {
        self.inner.host_cell_kind(kind)
    }
    fn resolve(&self, name: NameRef<'_>) -> SourceLookup {
        self.inner.resolve(name)
    }
    fn declared_fields(&self, relation: Relation) -> &'static [Column] {
        self.inner.declared_fields(relation)
    }
    fn field(&self, column: Column) -> CatalogField {
        self.inner.field(column)
    }
    fn description(&self) -> impl DescriptionServicePort + Send + Sync + use<C> {
        self.inner.description()
    }
    fn terms(&self) -> impl TermsServicePort + Send + Sync + use<C> {
        self.inner.terms()
    }
}

fn syntax_offers() -> [RelationOffer; 1] {
    [RelationOffer {
        relation: Relation::SyntaxTree,
        offered: Offered {
            numbered: Numbering::Numbered,
            expands: Expansions::Excluded,
            available: Availability::Available,
            absent: Presence::Absent,
        },
    }]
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
                &mut super::super::super::types::ClauseCollectionMemo::default(),
                &mut super::super::super::types::ActivePlanNodes::default(),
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

#[test]
fn disagreeing_classifiers_do_not_cross_contaminate_cached_requirements() {
    let service = super::super::super::factory::new(
        wiring::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    );
    check_classifier_isolation(&service);
}

fn check_classifier_isolation<S>(service: &S)
where
    S: RuleClausesServicePort,
{
    let (programs, _, _, _) = crate::screen::service_test::parity_programs();
    let rule = RuleOrdinal::from(3_u32);
    let offers = syntax_offers();
    let lang = ScreenLanguage {
        language: LanguageNumber::from(0_u32),
        kinds: &[],
        fields: &[],
        word_columns: &[],
        relations: &offers,
    };
    let expected_shape = ClauseList {
        items: vec![RawClause(Arc::new(BTreeSet::from([ClauseSpelling(
            "k:function".into(),
        )])))],
    };
    let expected_words = ClauseList {
        items: vec![RawClause(Arc::new(BTreeSet::from([ClauseSpelling(
            "target_fn".into(),
        )])))],
    };

    // Order A -> B across distinct types sharing one cache and language.
    let cache_ab = ScreenRequirements::for_programs(&programs);
    let accept_lookup = S::Clauses::from((service, &AcceptTargetFn)).cached_rule_requirements(
        &cache_ab,
        &programs,
        rule,
        ScreenTarget::Claimed(&lang),
    );
    assert_eq!(accept_lookup.inserted, InsertionState::Inserted);
    assert_eq!(accept_lookup.requirements.shape, expected_shape);
    assert_eq!(accept_lookup.requirements.words, expected_words);

    let deny_lookup = S::Clauses::from((service, &DenyTargetFn)).cached_rule_requirements(
        &cache_ab,
        &programs,
        rule,
        ScreenTarget::Claimed(&lang),
    );
    assert_eq!(deny_lookup.requirements.shape, expected_shape);
    assert!(
        deny_lookup.requirements.words.items.is_empty(),
        "denying classifier must not inherit accepting classifier's word clauses"
    );

    // Order Deny -> Accept across two instances of the same concrete classifier type.
    let cache_ba = ScreenRequirements::for_programs(&programs);
    let deny_policy = PolicyClassifier {
        allow_target_fn: false,
    };
    let accept_policy = PolicyClassifier {
        allow_target_fn: true,
    };
    let first_deny = S::Clauses::from((service, &deny_policy)).cached_rule_requirements(
        &cache_ba,
        &programs,
        rule,
        ScreenTarget::Claimed(&lang),
    );
    assert_eq!(first_deny.requirements.shape, expected_shape);
    assert_eq!(first_deny.requirements.words.items, []);

    let second_accept = S::Clauses::from((service, &accept_policy)).cached_rule_requirements(
        &cache_ba,
        &programs,
        rule,
        ScreenTarget::Claimed(&lang),
    );
    assert_eq!(second_accept.requirements.shape, expected_shape);
    assert_eq!(
        second_accept.requirements.words, expected_words,
        "accepting classifier must not be poisoned by an earlier denying instance of the same type"
    );
}

#[test]
fn concurrent_cold_miss_derives_once_and_dense_pages_and_overflow_reuse_cleanly() {
    let coverage_calls = Arc::new(AtomicUsize::new(0_usize));
    let baseline_calls = Arc::new(AtomicUsize::new(0_usize));
    let counting_service = super::super::super::factory::new(
        CountingCatalog {
            inner: wiring::relations(Off),
            tree_coverage_calls: Arc::clone(&coverage_calls),
        },
        crate::scan::service_test::test_catalog(),
        Off,
    );
    let single_service = super::super::super::factory::new(
        CountingCatalog {
            inner: wiring::relations(Off),
            tree_coverage_calls: Arc::clone(&baseline_calls),
        },
        crate::scan::service_test::test_catalog(),
        Off,
    );
    check_concurrent_and_sparse_slots(
        &counting_service,
        &coverage_calls,
        &single_service,
        &baseline_calls,
    );
}

fn check_concurrent_and_sparse_slots<S>(
    service: &S,
    coverage_calls: &AtomicUsize,
    single_service: &S,
    baseline_calls: &AtomicUsize,
) where
    S: RuleClausesServicePort + Sync,
{
    let (programs, _, _, _) = crate::screen::service_test::parity_programs();
    let offers = syntax_offers();
    let lang = ScreenLanguage {
        language: LanguageNumber::from(0_u32),
        kinds: &[],
        fields: &[],
        word_columns: &[],
        relations: &offers,
    };
    let rule = RuleOrdinal::from(3_u32);

    // Measure single cold derivation cost.
    let baseline_cache = ScreenRequirements::for_programs(&programs);
    let expected = <S as RuleClausesServicePort>::Clauses::from((single_service, &AcceptTargetFn))
        .cached_rule_requirements(
            &baseline_cache,
            &programs,
            rule,
            ScreenTarget::Claimed(&lang),
        );
    let expected_calls = baseline_calls.load(Ordering::Relaxed);
    assert!(expected_calls > 0_usize);

    // Race 8 worker threads on the exact same cold rule + target slot.
    let worker_count = 8_usize;
    let shared_cache = ScreenRequirements::for_programs(&programs);
    let barrier = Barrier::new(worker_count);
    let inserted_count = AtomicUsize::new(0_usize);
    std::thread::scope(|scope| {
        for _ in 0_usize..worker_count {
            let _handle = scope.spawn(|| {
                let _wait = barrier.wait();
                let lookup =
                    <S as RuleClausesServicePort>::Clauses::from((service, &AcceptTargetFn))
                        .cached_rule_requirements(
                            &shared_cache,
                            &programs,
                            rule,
                            ScreenTarget::Claimed(&lang),
                        );
                assert_eq!(lookup.requirements, expected.requirements);
                if lookup.inserted == InsertionState::Inserted {
                    let _prev = inserted_count.fetch_add(1_usize, Ordering::Relaxed);
                }
            });
        }
    });
    assert_eq!(
        inserted_count.load(Ordering::Relaxed),
        1_usize,
        "OnceLock::get_or_init must elect a single cold-start writer"
    );
    assert_eq!(
        coverage_calls.load(Ordering::Relaxed),
        expected_calls,
        "concurrent cold misses must execute raw requirement derivation once"
    );

    // Verify dense page 0, dense page 1 (>=64), rule overflow (>=4096), and language overflow (>=16).
    let slot_cache = ScreenRequirements::for_programs(&programs);
    let rules = [
        RuleOrdinal::from(0_u32),
        RuleOrdinal::from(65_u32),
        RuleOrdinal::from(5000_u32),
    ];
    let languages = [
        LanguageNumber::from(0_u32),
        LanguageNumber::from(15_u32),
        LanguageNumber::from(17_u32),
    ];
    for candidate_rule in rules {
        for lang_num in languages {
            let lang_spec = ScreenLanguage {
                language: lang_num,
                kinds: &[],
                fields: &[],
                word_columns: &[],
                relations: &offers,
            };
            let first = <S as RuleClausesServicePort>::Clauses::from((service, &AcceptTargetFn))
                .cached_rule_requirements(
                    &slot_cache,
                    &programs,
                    candidate_rule,
                    ScreenTarget::Claimed(&lang_spec),
                );
            assert_eq!(first.inserted, InsertionState::Inserted);
            let second = <S as RuleClausesServicePort>::Clauses::from((service, &AcceptTargetFn))
                .cached_rule_requirements(
                    &slot_cache,
                    &programs,
                    candidate_rule,
                    ScreenTarget::Claimed(&lang_spec),
                );
            assert_eq!(second.inserted, InsertionState::Reused);
            assert_eq!(first.requirements, second.requirements);
        }
    }
}
