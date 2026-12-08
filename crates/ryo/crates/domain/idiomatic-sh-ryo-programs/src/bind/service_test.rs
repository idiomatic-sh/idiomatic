//! Unit tests for owner-side program binding, selectors, determinism, and kind-word forwarding.

use super::interface::Bind as _;
use super::service::{
    BindEnv, BindService, bindings, bound_programs, crossings, cut, emit, input, node, plan, reads,
};
use super::types::{
    BindEntry, BindLanguage, BindRequest, BoundCrossing, BoundEmit, BoundKey, BoundRule,
    FilledRead, InputSource, RuleReads, TreeNeed,
};
use crate::cases::{
    MockLower, MockPrepare, TestEnv, base, bind_with, build_programs, catalog_rel, local_rule,
    lock, ordinary_worker, plan_rel, sample_language,
};
use instrumentation::Off;
use ryo_operators::{
    ColumnSet, HostedNumber, LogicalProgram, OperatorFault, PlanNodeId, Prepare, PreparedProgram,
    RelationInput, RuleOrdinal, StepNumber,
};
use ryo_plan::{BindingNumber, RelationSource, RuleCut};
use ryo_relations::{CatalogService, Relation, RelationName};
use ryo_symbols::{FrozenDictionary, Intern, TextId};
use ryo_table::{CellWord, ColumnNumber, Count};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Recording [`Prepare`] mock capturing forwarded `kind_words`.
#[derive(Clone, Default)]
struct KindWordsPrepare(Arc<Mutex<Vec<Vec<Count>>>>);

impl Prepare for KindWordsPrepare {
    fn prepare(
        &self,
        _p: &LogicalProgram<'_>,
        kind_words: &[CellWord],
        _dict: &mut impl Intern,
    ) -> Result<PreparedProgram, OperatorFault> {
        lock(&self.0).push(
            kind_words
                .iter()
                .map(|w| Count::from(usize::try_from(u64::from(*w)).unwrap_or(usize::MAX)))
                .collect(),
        );
        Ok(PreparedProgram::default())
    }
}

/// Bind environment recording `kind_words`.
struct KindWordsBindEnv;
impl BindEnv for KindWordsBindEnv {
    type Lower = MockLower;
    type Prepare = KindWordsPrepare;
    type Catalog = CatalogService;
    type Instruments = Off;
}

#[test]
fn bound_programs_constructor_exposes_all_selectors() {
    let ord0 = RuleOrdinal::from(0_u32);
    let b0 = BindingNumber(Count::from(0_usize));
    let node0 = PlanNodeId::from(0_u32);
    let crossing = BoundCrossing {
        keys: vec![BoundKey {
            column: ColumnNumber::from(0_u32),
            word: TextId::from(7_u32),
        }]
        .into_boxed_slice(),
    };
    let bound_emit = BoundEmit {
        node: node0,
        subject: ColumnNumber::from(0_u32),
        key: vec![ColumnNumber::from(1_u32)].into_boxed_slice(),
    };
    let entry = BindEntry {
        rule: ord0,
        binding: b0,
        result: Ok(BoundRule {
            emit: bound_emit.clone(),
            cut: RuleCut::FileLocal,
            reads: RuleReads {
                filled: vec![FilledRead {
                    relation: Relation::Function,
                    demand: ryo_operators::Demand::Columns(ColumnSet(Box::new([]))),
                }]
                .into_boxed_slice(),
                declared: Box::new([]),
                tree: vec![TreeNeed::Words].into_boxed_slice(),
                hosted: Box::new([]),
            },
            crossings: vec![crossing.clone()].into_boxed_slice(),
        }),
    };
    let constructed = bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::from([(b0, vec![node0])])),
        vec![InputSource::Filled(Relation::Function)],
        vec![entry],
    );
    assert_eq!(bindings(&constructed, ord0), &[b0]);
    assert!(ryo_operators::prepare::service::refused(plan(&constructed)).is_empty());
    assert!(matches!(cut(&constructed, b0), RuleCut::FileLocal));
    assert_eq!(emit(&constructed, b0), &bound_emit);
    assert_eq!(node(&constructed, b0, StepNumber::from(0_usize)), node0);
    assert_eq!(
        input(&constructed, RelationInput::from(0_u32)),
        InputSource::Filled(Relation::Function)
    );
    assert_eq!(crossings(&constructed, b0), &[crossing]);
    let Ok(rule_reads) = reads(&constructed, b0) else {
        panic!("expected accepted reads");
    };
    assert_eq!(rule_reads.filled.len(), 1);
    assert_eq!(rule_reads.tree.as_ref(), &[TreeNeed::Words]);
}

#[test]
fn public_compiled_independent_rules_keep_exact_per_rule_source_declarations() {
    let [ord0, ord1] = [0_u32, 1].map(RuleOrdinal::from);
    let loaded = build_programs(
        vec![
            plan_rel("alpha-decl", RelationSource::Declared),
            plan_rel("beta-decl", RelationSource::Declared),
            catalog_rel(Relation::Function),
            plan_rel(
                "caller-h",
                RelationSource::Hosted(HostedNumber::from(0_u32)),
            ),
        ],
        vec![
            local_rule(ord0, vec![base(0), base(2)], 0),
            local_rule(ord1, vec![base(1), base(3)], 0),
        ],
    );
    let [b0, b1] = [0_usize, 1].map(|i| BindingNumber(Count::from(i)));
    let lang = sample_language();
    let workers = [ordinary_worker(ord0, b0), ordinary_worker(ord1, b1)];
    let bound = bind_with(
        &loaded,
        BindLanguage::Claimed(&lang),
        &workers,
        MockPrepare::default(),
    );
    let r0 = reads(&bound, b0).unwrap_or_else(|err| panic!("b0 must succeed: {err}"));
    let r1 = reads(&bound, b1).unwrap_or_else(|err| panic!("b1 must succeed: {err}"));
    assert_eq!(
        r0.declared.as_ref(),
        &[RelationName::from("alpha-decl".to_owned())]
    );
    assert_eq!(r0.filled.len(), 1);
    assert_eq!(r0.filled[0].relation, Relation::Function);
    assert!(r0.hosted.is_empty());
    assert_eq!(
        r1.declared.as_ref(),
        &[RelationName::from("beta-decl".to_owned())]
    );
    assert!(r1.filled.is_empty());
    assert_eq!(r1.hosted.as_ref(), &[HostedNumber::from(0_u32)]);
    assert_eq!(
        input(&bound, RelationInput::from(0_u32)),
        InputSource::Named(RelationName::from("alpha-decl".to_owned()))
    );
    assert_eq!(
        input(&bound, RelationInput::from(2_u32)),
        InputSource::Filled(Relation::Function)
    );
    assert_eq!(
        input(&bound, RelationInput::from(3_u32)),
        InputSource::Hosted(HostedNumber::from(0_u32))
    );
}

#[test]
fn two_binds_give_equal_reads() {
    let ord = RuleOrdinal::from(0_u32);
    let loaded = build_programs(
        vec![
            catalog_rel(Relation::Function),
            plan_rel("alpha-decl", RelationSource::Declared),
        ],
        vec![local_rule(ord, vec![base(0), base(1)], 0)],
    );
    let binder = BindService::<TestEnv>::new(
        MockLower::empty(),
        MockPrepare::default(),
        CatalogService,
        Off,
    );
    let b0 = BindingNumber(Count::from(0_usize));
    let lang = sample_language();
    let workers = [ordinary_worker(ord, b0)];
    let req = BindRequest {
        language: BindLanguage::Claimed(&lang),
        bindings: &workers,
        kind_words: &[],
    };
    let mut w1 = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut w2 = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let first = binder.bind(&loaded, req, &mut w1);
    let second = binder.bind(&loaded, req, &mut w2);
    let r1 = reads(&first, b0).unwrap_or_else(|err| panic!("first bind succeeds: {err}"));
    let r2 = reads(&second, b0).unwrap_or_else(|err| panic!("second bind succeeds: {err}"));
    assert_eq!(r1.declared, r2.declared);
    assert_eq!(r1.tree, r2.tree);
    assert_eq!(r1.hosted, r2.hosted);
    assert_eq!(r1.filled.len(), r2.filled.len());
    assert_eq!(emit(&first, b0), emit(&second, b0));
    assert_eq!(
        input(&first, RelationInput::from(0_u32)),
        input(&second, RelationInput::from(0_u32))
    );
    let _p1 = plan(&first);
    let _p2 = plan(&second);
}

#[test]
fn bind_passes_kind_words_only_for_claimed_language() {
    let ord = RuleOrdinal::from(0_u32);
    let loaded = build_programs(
        vec![catalog_rel(Relation::Function)],
        vec![local_rule(ord, vec![base(0)], 0)],
    );
    let prepare = KindWordsPrepare::default();
    let binder = BindService::<KindWordsBindEnv>::new(
        MockLower::empty(),
        prepare.clone(),
        CatalogService,
        Off,
    );
    let b0 = BindingNumber(Count::from(0_usize));
    let lang = sample_language();
    let workers = [ordinary_worker(ord, b0)];
    let kind_words = [CellWord::from(10_u64), CellWord::from(20_u64)];
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let _claimed = binder.bind(
        &loaded,
        BindRequest {
            language: BindLanguage::Claimed(&lang),
            bindings: &workers,
            kind_words: &kind_words,
        },
        &mut words,
    );
    let _unclaimed = binder.bind(
        &loaded,
        BindRequest {
            language: BindLanguage::Unclaimed,
            bindings: &workers,
            kind_words: &kind_words,
        },
        &mut words,
    );
    let seen = lock(&prepare.0).clone();
    assert_eq!(
        seen[0].as_slice(),
        &[Count::from(10_usize), Count::from(20_usize)]
    );
    assert_eq!(seen[1].as_slice(), &[]);
}
