//! Unit tests for file-step input classification, tree needs, and unclaimed/refusal semantics.
use super::interface::ClassificationServicePort;
use crate::bind::interface::BindServicePort as _;
use crate::bind::service as bind;
use crate::bind::service::{bindings, emit, input, node};
use crate::bind::types::{BindLanguage, BindRequest, BoundPrograms, InputSource, TreeNeed};
use crate::cases::{MockLower, MockPrepare, base, catalog_rel, local_rule, plan_rel, simple_emit};
use crate::selection::interface::SelectionServicePort as _;
use crate::selection::types::BindParts;
use crate::{cases, lower_fixture};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::{
    AntijoinArguments, FitsRenderedArguments, HostedNumber, OperatorCall, PreparedProgram,
    RelationInput, RenderSyntaxArguments, RuleOrdinal, StepNumber, StepScope,
};
use ryo_plan::lower::types::{
    BaseAlias, BindingNumber, BindingSlice, GivenBase, PlannedRule, RelationSource, RuleEmit,
    WorkerRule,
};
use ryo_plan::partition::types::{Cut, FileSlice, RuleCut, RuleSlice};
use ryo_relations::CatalogService;
use ryo_relations::catalog::interface::Catalog;
use ryo_relations::catalog::types::{
    Column, ColumnKeyness, ColumnLookup, Expansions, FactForm, NameRef, NodeExtent, Relation,
    RelationLookup, RowScope, TreeCoverage, TreeReading,
};
use ryo_relations::description::types::{HostKind, RelationName};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::{CellKind, ColumnName, Count};
use std::collections::BTreeMap;

/// Custom catalog delegating to [`CatalogService`] with per-relation scope overrides.
#[derive(Clone, Default)]
struct ScopeOverrideCatalog {
    /// Explicit per-relation scope overrides.
    scopes: BTreeMap<Relation, RowScope>,
}

impl Catalog for ScopeOverrideCatalog {
    fn all(&self) -> &'static [Relation] {
        CatalogService.all()
    }
    fn column_name(&self, column: Column) -> NameRef<'static> {
        CatalogService.column_name(column)
    }
    fn column_named(&self, relation: Relation, text: NameRef<'_>) -> ColumnLookup {
        CatalogService.column_named(relation, text)
    }
    fn columns(&self, relation: Relation) -> &'static [Column] {
        CatalogService.columns(relation)
    }
    fn covers_own_tree_for(&self, relation: Relation, expansions: Expansions) -> TreeCoverage {
        CatalogService.covers_own_tree_for(relation, expansions)
    }
    fn effective_extent(&self, extent: NodeExtent, expansions: Expansions) -> NodeExtent {
        CatalogService.effective_extent(extent, expansions)
    }
    fn fact_form(&self, relation: Relation) -> FactForm {
        CatalogService.fact_form(relation)
    }
    fn host_cell_kind(&self, kind: HostKind) -> CellKind {
        CatalogService.host_cell_kind(kind)
    }
    fn is_key(&self, column: Column) -> ColumnKeyness {
        CatalogService.is_key(column)
    }
    fn key_columns(&self, relation: Relation) -> &'static [Column] {
        CatalogService.key_columns(relation)
    }
    fn kind(&self, column: Column) -> CellKind {
        CatalogService.kind(column)
    }
    fn kinds(&self, relation: Relation) -> &'static [CellKind] {
        CatalogService.kinds(relation)
    }
    fn name(&self, relation: Relation) -> NameRef<'static> {
        CatalogService.name(relation)
    }
    fn number_of(&self, relation: Relation) -> Count {
        CatalogService.number_of(relation)
    }
    fn relation_named(&self, text: NameRef<'_>) -> RelationLookup {
        CatalogService.relation_named(text)
    }
    fn relation_of(&self, column: Column) -> Relation {
        CatalogService.relation_of(column)
    }
    fn scope_of(&self, relation: Relation) -> RowScope {
        self.scopes
            .get(&relation)
            .copied()
            .unwrap_or_else(|| CatalogService.scope_of(relation))
    }
    fn tree_reading(&self, relation: Relation) -> TreeReading {
        CatalogService.tree_reading(relation)
    }
}

/// Read the string form of a binding's refusal error, if any.
fn err_text(bound: &BoundPrograms, binding: BindingNumber) -> Option<String> {
    bind::reads(bound, binding).err().map(ToString::to_string)
}

#[test]
fn reads_unclaimed() {
    let [o0, o1, o2, o3] = [0_u32, 1, 2, 3].map(RuleOrdinal::from);
    let [b0, b1, b2, b3] = [0_usize, 1, 2, 3].map(|i| BindingNumber(Count::from(i)));
    let loaded = lower_fixture::build_programs(
        vec![
            plan_rel("unknown-decl", RelationSource::Declared),
            catalog_rel(Relation::FilesystemExecutable),
            plan_rel(
                "caller-h",
                RelationSource::Hosted(HostedNumber::from(0_u32)),
            ),
            catalog_rel(Relation::Function),
            catalog_rel(Relation::Comment),
        ],
        vec![
            local_rule(o0, vec![base(0)], 0),
            local_rule(o1, vec![base(1), base(2)], 0),
            local_rule(o2, vec![base(3)], 0),
            local_rule(o3, vec![base(4)], 0),
        ],
    );
    let mut catalog = ScopeOverrideCatalog::default();
    let _p1 = catalog.scopes.insert(Relation::Function, RowScope::File);
    let _p2 = catalog.scopes.insert(Relation::Comment, RowScope::Project);
    let binder = crate::factory::new(BindParts {
        lower: MockLower::empty(lower_fixture::real_lower()),
        prepare: lower_fixture::scripted_prepare(
            MockPrepare::default(),
            ryo_symbols::factory::new(Off),
        ),
        catalog,
        dictionaries: ryo_symbols::factory::new(Off),
        instruments: Off,
    })
    .binder();
    let workers = [
        cases::ordinary_worker(o0, b0),
        cases::ordinary_worker(o1, b1),
        cases::ordinary_worker(o2, b2),
        cases::ordinary_worker(o3, b3),
    ];
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let bound = binder.bind(
        &loaded,
        BindRequest {
            language: BindLanguage::Unclaimed,
            bindings: &workers,
            kind_words: &[],
        },
        &mut words,
    );
    let undeclared_reads = bind::reads(&bound, b0).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        undeclared_reads.declared.as_ref(),
        &[RelationName::from("unknown-decl".to_owned())]
    );
    assert_eq!(
        input(&bound, RelationInput::from(0_u32)),
        InputSource::Named(RelationName::from("unknown-decl".to_owned()))
    );
    let fs_reads = bind::reads(&bound, b1).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        (fs_reads.filled[0].relation, fs_reads.hosted.as_ref()),
        (
            Relation::FilesystemExecutable,
            &[HostedNumber::from(0_u32)][..]
        )
    );
    let file_reads = bind::reads(&bound, b2).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(file_reads.filled[0].relation, Relation::Function);
    assert_eq!(
        input(&bound, RelationInput::from(3_u32)),
        InputSource::Filled(Relation::Function)
    );
    assert_eq!(
        err_text(&bound, b3).as_deref(),
        Some("comment needs closed project facts")
    );
    assert_eq!(
        input(&bound, RelationInput::from(4_u32)),
        InputSource::Project(RelationName::from("comment".to_owned()))
    );
}

#[test]
fn binding_refusals_keep_their_sentences() {
    let [ord, ord_proj] = [0_u32, 1].map(RuleOrdinal::from);
    let [b_ok, b_decl, b_proj] = [0_usize, 1, 2].map(|i| BindingNumber(Count::from(i)));
    let loaded = lower_fixture::build_programs(
        vec![
            plan_rel("undeclared-override", RelationSource::Declared),
            catalog_rel(Relation::PackageDependency),
            catalog_rel(Relation::SyntaxTree),
        ],
        vec![
            PlannedRule {
                rule: ord,
                steps: [0_u32, 1, 2]
                    .into_iter()
                    .map(|i| OperatorCall::Base(RelationInput::from(i)))
                    .collect(),
                emit: RuleEmit::Written(simple_emit(StepNumber::from(2_usize))),
                cut: RuleCut::Split(Cut {
                    steps: vec![StepScope::PerFile, StepScope::CrossFile, StepScope::PerFile],
                    crossing: Vec::new(),
                    emit: StepScope::PerFile,
                }),
                slice: RuleSlice::Unsliced,
                scopes: vec![StepScope::PerFile, StepScope::CrossFile, StepScope::PerFile],
            },
            local_rule(ord_proj, vec![base(1)], 0),
        ],
    );
    let lang = cases::sample_language();
    let workers = [
        WorkerRule {
            rule: ord,
            given: vec![GivenBase {
                relation: RelationInput::from(0_u32),
                alias: BaseAlias::from(1_u32),
            }],
            binding: b_ok,
            slice: BindingSlice::Ordinary,
        },
        cases::ordinary_worker(ord, b_decl),
        cases::ordinary_worker(ord_proj, b_proj),
    ];
    let bound = lower_fixture::bind_with(
        &loaded,
        BindLanguage::Claimed(&lang),
        &workers,
        MockPrepare::default(),
    );
    assert_eq!(bindings(&bound, ord), &[b_ok, b_decl]);
    assert_eq!(
        crate::bind::service::reads(&bound, b_ok)
            .unwrap_or_else(|err| panic!("{err}"))
            .tree
            .as_ref(),
        &[TreeNeed::Words]
    );
    assert_eq!(
        emit(&bound, b_ok).node,
        node(&bound, b_ok, StepNumber::from(2_usize))
    );
    let decl_reads = bind::reads(&bound, b_decl).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        decl_reads.declared.as_ref(),
        &[RelationName::from("undeclared-override".to_owned())]
    );
    assert_eq!(
        input(&bound, RelationInput::from(0_u32)),
        InputSource::Named(RelationName::from("undeclared-override".to_owned()))
    );
    assert_eq!(
        err_text(&bound, b_proj).as_deref(),
        Some("package-dependency needs closed project facts")
    );
}

#[test]
fn clause_only_tree_need() {
    let [o0, o1, o2] = [0_u32, 1, 2].map(RuleOrdinal::from);
    let [b0, b1, b2] = [0_usize, 1, 2].map(|i| BindingNumber(Count::from(i)));
    let loaded = lower_fixture::build_programs(
        vec![catalog_rel(Relation::Function)],
        vec![
            local_rule(o0, vec![base(0)], 0),
            local_rule(
                o1,
                vec![
                    base(0),
                    OperatorCall::RenderSyntax(RenderSyntaxArguments {
                        from: StepNumber::from(0_usize),
                        node: ColumnName::from("file".to_owned()),
                        context: ryo_operators::LiteralText::from("expr".to_owned()),
                        output: ColumnName::from("out".to_owned()),
                    }),
                ],
                1,
            ),
            local_rule(
                o2,
                vec![
                    base(0),
                    OperatorCall::FitsRendered(FitsRenderedArguments {
                        from: StepNumber::from(0_usize),
                        texts: vec![ColumnName::from("file".to_owned())],
                        literals: Vec::new(),
                        span: ColumnName::from("span".to_owned()),
                        max_line: ryo_operators::WholeNumber::from(80_i64),
                        tab_width: ryo_operators::WholeNumber::from(4_i64),
                    }),
                ],
                1,
            ),
        ],
    );
    let prepare = MockPrepare::default();
    cases::lock(&prepare.answers).push_back(Ok(PreparedProgram::default()));
    let lang = cases::sample_language();
    let workers = [
        cases::ordinary_worker(o0, b0),
        cases::ordinary_worker(o1, b1),
        cases::ordinary_worker(o2, b2),
    ];
    let bound = lower_fixture::bind_with(&loaded, BindLanguage::Claimed(&lang), &workers, prepare);
    assert!(
        crate::bind::service::reads(&bound, b0)
            .unwrap_or_else(|err| panic!("{err}"))
            .tree
            .is_empty()
    );
    assert_eq!(
        crate::bind::service::reads(&bound, b1)
            .unwrap_or_else(|err| panic!("{err}"))
            .tree
            .as_ref(),
        &[TreeNeed::Render]
    );
    assert_eq!(
        crate::bind::service::reads(&bound, b2)
            .unwrap_or_else(|err| panic!("{err}"))
            .tree
            .as_ref(),
        &[TreeNeed::Render]
    );
}

#[test]
fn project_only_input_and_unclaimed_node_table_and_unsliced_refusal() {
    let [ord_proj, ord_tree] = [0_u32, 1].map(RuleOrdinal::from);
    let [b0, b1, b2] = [0_usize, 1, 2].map(|i| BindingNumber(Count::from(i)));
    let loaded = lower_fixture::build_programs(
        vec![
            catalog_rel(Relation::PackageDependency),
            catalog_rel(Relation::SyntaxTree),
        ],
        vec![
            PlannedRule {
                rule: ord_proj,
                steps: vec![base(0)],
                emit: RuleEmit::Written(simple_emit(StepNumber::from(0_usize))),
                cut: RuleCut::ProjectOnly,
                slice: RuleSlice::Unsliced,
                scopes: vec![StepScope::CrossFile],
            },
            local_rule(ord_tree, vec![base(1)], 0),
        ],
    );
    let workers = [
        cases::ordinary_worker(ord_proj, b0),
        cases::ordinary_worker(ord_tree, b1),
        WorkerRule {
            rule: ord_tree,
            given: Vec::new(),
            binding: b2,
            slice: BindingSlice::FileSlice,
        },
    ];
    let bound = lower_fixture::bind_with(
        &loaded,
        BindLanguage::Unclaimed,
        &workers,
        MockPrepare::default(),
    );
    assert!(
        crate::bind::service::reads(&bound, b0)
            .unwrap_or_else(|err| panic!("{err}"))
            .filled
            .is_empty()
    );
    assert!(
        crate::bind::service::reads(&bound, b1)
            .unwrap_or_else(|err| panic!("{err}"))
            .filled
            .is_empty()
    );
    assert_eq!(err_text(&bound, b2).as_deref(), Some("no engine schema"));
    assert_eq!(
        input(&bound, RelationInput::from(0_u32)),
        InputSource::Project(RelationName::from("package-dependency".to_owned()))
    );
    assert_eq!(
        input(&bound, RelationInput::from(1_u32)),
        InputSource::Absent
    );
}

#[test]
fn file_slice_accepts_sliced_project_catalog_relation_as_project_input() {
    let ord = RuleOrdinal::from(0_u32);
    let b_slice = BindingNumber(Count::from(0_usize));
    let loaded = lower_fixture::build_programs(
        vec![catalog_rel(Relation::ModuleIdentity)],
        vec![PlannedRule {
            rule: ord,
            steps: vec![base(0)],
            emit: RuleEmit::Written(simple_emit(StepNumber::from(0_usize))),
            cut: RuleCut::Split(Cut {
                steps: vec![StepScope::CrossFile],
                crossing: Vec::new(),
                emit: StepScope::CrossFile,
            }),
            slice: RuleSlice::Sliced(FileSlice {
                relations: vec![Relation::ModuleIdentity],
                steps: vec![StepScope::PerFile],
            }),
            scopes: vec![StepScope::CrossFile],
        }],
    );
    let workers = [WorkerRule {
        rule: ord,
        given: Vec::new(),
        binding: b_slice,
        slice: BindingSlice::FileSlice,
    }];
    let bound = lower_fixture::bind_with(
        &loaded,
        BindLanguage::Unclaimed,
        &workers,
        MockPrepare::default(),
    );
    let read_inputs = bind::reads(&bound, b_slice).expect(
        "FileSlice binding reading a sliced project relation must be accepted, not refused",
    );
    assert!(
        read_inputs.tree.is_empty(),
        "FileSlice binding reading a sliced project relation needs no syntax tree"
    );
    assert_eq!(
        input(&bound, RelationInput::from(0_u32)),
        InputSource::Project(RelationName::from("module-identity".to_owned()))
    );
}

#[test]
fn tail_antijoin_partitions_gate_versus_tail_filled_and_tree_reads() {
    let ord = RuleOrdinal::from(0_u32);
    let b0 = BindingNumber(Count::from(0_usize));
    let loaded = lower_fixture::build_programs(
        vec![
            catalog_rel(Relation::Function),
            catalog_rel(Relation::SyntaxTree),
            catalog_rel(Relation::Comment),
            catalog_rel(Relation::FilesystemLine),
        ],
        vec![local_rule(
            ord,
            vec![
                base(0), // step 0: Function (gate)
                base(1), // step 1: SyntaxTree (tail-only -> Words)
                base(2), // step 2: Comment (tail-only -> filled)
                base(3), // step 3: FilesystemLine (tail-only -> engine filled)
                OperatorCall::Antijoin(AntijoinArguments {
                    left: StepNumber::from(0_usize),
                    right: StepNumber::from(2_usize),
                    left_on: vec![ColumnName::from("id".to_owned())],
                    right_on: vec![ColumnName::from("id".to_owned())],
                }),
            ],
            4,
        )],
    );
    let lang = cases::sample_language();
    let workers = [cases::ordinary_worker(ord, b0)];
    let bound = lower_fixture::bind_with(
        &loaded,
        BindLanguage::Claimed(&lang),
        &workers,
        MockPrepare::default(),
    );
    let all_reads = bind::reads(&bound, b0).expect("binding succeeds");
    let gate = bind::gate_reads(&bound, b0).expect("gate_reads succeeds");

    // Full reads still cover every file step (for walker needs and partial-read checks).
    assert!(
        all_reads
            .filled
            .iter()
            .any(|read| read.relation == Relation::Function)
    );
    assert!(
        all_reads
            .filled
            .iter()
            .any(|read| read.relation == Relation::Comment)
    );
    assert!(
        all_reads
            .filled
            .iter()
            .any(|read| read.relation == Relation::FilesystemLine)
    );
    assert!(all_reads.tree.contains(&TreeNeed::Words));

    // Gate partition includes ONLY Function; tail-only Comment, FilesystemLine, and Words are deferred!
    assert_eq!(gate.gate_filled.len(), 1_usize);
    assert_eq!(gate.gate_filled[0].relation, Relation::Function);
    assert!(
        gate.tail_filled
            .iter()
            .any(|read| read.relation == Relation::Comment)
    );
    assert!(
        gate.tail_filled
            .iter()
            .any(|read| read.relation == Relation::FilesystemLine)
    );
    assert!(
        gate.gate_tree.is_empty(),
        "tail-only SyntaxTree read must not leak into gate_tree: {:?}",
        gate.gate_tree
    );
    assert_eq!(gate.tail_tree, &[TreeNeed::Words]);
}

#[test]
fn classify_bindings_retains_missing_rules_without_submitting_workers() {
    let kit = Recorder::default();
    check(
        &super::factory::new(
            CatalogService,
            ryo_symbols::factory::new(kit.clone()),
            kit.clone(),
        ),
        &kit,
    );
}
fn check(owner: &impl ClassificationServicePort, kit: &Recorder) {
    let programs = lower_fixture::build_programs(Vec::new(), Vec::new());
    let workers = [cases::ordinary_worker(
        RuleOrdinal::from(42_u32),
        BindingNumber(0.into()),
    )];
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let classified = owner.classify_bindings(
        &programs,
        &BindRequest {
            language: BindLanguage::Unclaimed,
            bindings: &workers,
            kind_words: &[],
        },
        &mut words,
    );
    assert_eq!(classified.merge_rules.len(), 0);
    assert_eq!(classified.attempts.len(), 0);
    assert!(matches!(
        classified.slots.as_slice(),
        [
            crate::bind::concepts::binding_merge::types::BindingSlot::Refused {
                refusal: crate::load::types::RuleRefusal::NoEngineSchema,
                ..
            }
        ]
    ));
    let recording = kit.snapshot().unwrap();
    let points = &recording.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_programs::bind::concepts::classification::service::classify_bindings"].calls,
        1
    );
    assert_eq!(points["programs.bind.rule"].calls, 1);

    let accepted = RuleOrdinal::from(25_u32);
    let loaded = lower_fixture::build_programs(
        vec![catalog_rel(Relation::Function)],
        vec![local_rule(accepted, vec![base(0)], 0)],
    );
    let lang = cases::sample_language();
    let requested = [
        cases::ordinary_worker(accepted, BindingNumber(4.into())),
        cases::ordinary_worker(RuleOrdinal::from(43_u32), BindingNumber(9.into())),
    ];
    let request = BindRequest {
        language: BindLanguage::Claimed(&lang),
        bindings: &requested,
        kind_words: &[],
    };
    let expected = vec![cases::ordinary_worker(accepted, BindingNumber(4.into()))];
    assert_eq!(
        owner
            .classify_bindings(&loaded, &request, &mut words)
            .merge_rules,
        expected
    );
}
