//! Unit tests for file-step input classification, tree needs, and unclaimed/refusal semantics.
use super::interface::ClassificationServicePort;
use crate::bind::interface::BindServicePort as _;
use crate::bind::types::BoundBindingsView;
use crate::bind::types::BoundEmitView;
use crate::bind::types::BoundGateReadsView;
use crate::bind::types::BoundInputView;
use crate::bind::types::BoundNodeView;
use crate::bind::types::BoundReadsView;
use ryo_relations::catalog::types::{CatalogField, SourceLookup};
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::form::interface::FormServicePort;
use ryo_relations::row_writer::interface::RowWriterServicePort;
use ryo_relations::terms::interface::TermsServicePort;

use crate::bind::types::BindLanguage;
use crate::bind::types::BindRequest;
use crate::bind::types::BoundPrograms;
use crate::bind::types::InputSource;
use crate::bind::types::TreeNeed;
use crate::cases;
use crate::cases::MockLower;
use crate::cases::MockPrepare;
use crate::cases::base;
use crate::cases::catalog_rel;
use crate::cases::local_rule;
use crate::cases::plan_rel;
use crate::cases::simple_emit;
use crate::composition::BindParts;
use crate::lower_fixture;
use crate::selection::interface::SelectionServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::operator_catalog::types::AntijoinArguments;
use ryo_operators::operator_catalog::types::FitsRenderedArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::RenderSyntaxArguments;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::RelationSource;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::lower::types::BaseAlias;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::GivenBase;
use ryo_plan::lower::types::PlannedRule;
use ryo_plan::lower::types::WorkerRule;
use ryo_plan::partition::types::Cut;
use ryo_plan::partition::types::FileSlice;
use ryo_plan::partition::types::RuleCut;
use ryo_plan::partition::types::RuleSlice;

use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::catalog::types::Column;
use ryo_relations::catalog::types::ColumnKeyness;
use ryo_relations::catalog::types::ColumnLookup;
use ryo_relations::catalog::types::Expansions;
use ryo_relations::catalog::types::FactForm;
use ryo_relations::catalog::types::NameRef;
use ryo_relations::catalog::types::NodeExtent;
use ryo_relations::catalog::types::Relation;
use ryo_relations::catalog::types::RelationLookup;
use ryo_relations::catalog::types::RowScope;
use ryo_relations::catalog::types::TreeCoverage;
use ryo_relations::catalog::types::TreeReading;
use ryo_relations::description::types::HostKind;
use ryo_relations::description::types::RelationName;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Custom catalog delegating to [`crate::graph::relations(Off)`] with per-relation scope overrides.
#[derive(Clone, Default)]
struct ScopeOverrideCatalog {
    /// Explicit per-relation scope overrides.
    scopes: BTreeMap<Relation, RowScope>,
}

impl Catalog for ScopeOverrideCatalog {
    fn terms(&self) -> impl TermsServicePort + Send + Sync + use<> {
        crate::graph::relations(Off).terms()
    }
    fn description(&self) -> impl DescriptionServicePort + Send + Sync + use<> {
        crate::graph::relations(Off).description()
    }
    fn field(&self, column: Column) -> CatalogField {
        crate::graph::relations(Off).field(column)
    }
    fn declared_fields(&self, relation: Relation) -> &'static [Column] {
        crate::graph::relations(Off).declared_fields(relation)
    }
    fn resolve(&self, name: NameRef<'_>) -> SourceLookup {
        crate::graph::relations(Off).resolve(name)
    }
    fn form(&self) -> impl FormServicePort + Clone + Send + Sync + use<> {
        crate::graph::relations(Off).form()
    }
    fn row_writer(&self) -> impl RowWriterServicePort + Clone + Send + Sync + use<> {
        crate::graph::relations(Off).row_writer()
    }
    fn cells(&self) -> impl CellsServicePort + Clone + Send + Sync + use<> {
        crate::graph::relations(Off).cells()
    }
    fn all(&self) -> &'static [Relation] {
        crate::graph::relations(Off).all()
    }
    fn column_name(&self, column: Column) -> NameRef<'static> {
        crate::graph::relations(Off).column_name(column)
    }
    fn column_named(&self, relation: Relation, text: NameRef<'_>) -> ColumnLookup {
        crate::graph::relations(Off).column_named(relation, text)
    }
    fn columns(&self, relation: Relation) -> &'static [Column] {
        crate::graph::relations(Off).columns(relation)
    }
    fn covers_own_tree_for(&self, relation: Relation, expansions: Expansions) -> TreeCoverage {
        crate::graph::relations(Off).covers_own_tree_for(relation, expansions)
    }
    fn effective_extent(&self, extent: NodeExtent, expansions: Expansions) -> NodeExtent {
        crate::graph::relations(Off).effective_extent(extent, expansions)
    }
    fn fact_form(&self, relation: Relation) -> FactForm {
        crate::graph::relations(Off).fact_form(relation)
    }
    fn host_cell_kind(&self, kind: HostKind) -> CellKind {
        crate::graph::relations(Off).host_cell_kind(kind)
    }
    fn is_key(&self, column: Column) -> ColumnKeyness {
        crate::graph::relations(Off).is_key(column)
    }
    fn key_columns(&self, relation: Relation) -> &'static [Column] {
        crate::graph::relations(Off).key_columns(relation)
    }
    fn kind(&self, column: Column) -> CellKind {
        crate::graph::relations(Off).kind(column)
    }
    fn kinds(&self, relation: Relation) -> &'static [CellKind] {
        crate::graph::relations(Off).kinds(relation)
    }
    fn name(&self, relation: Relation) -> NameRef<'static> {
        crate::graph::relations(Off).name(relation)
    }
    fn number_of(&self, relation: Relation) -> Count {
        crate::graph::relations(Off).number_of(relation)
    }
    fn relation_named(&self, text: NameRef<'_>) -> RelationLookup {
        crate::graph::relations(Off).relation_named(text)
    }
    fn relation_of(&self, column: Column) -> Relation {
        crate::graph::relations(Off).relation_of(column)
    }
    fn scope_of(&self, relation: Relation) -> RowScope {
        self.scopes
            .get(&relation)
            .copied()
            .unwrap_or_else(|| crate::graph::relations(Off).scope_of(relation))
    }
    fn tree_reading(&self, relation: Relation) -> TreeReading {
        crate::graph::relations(Off).tree_reading(relation)
    }
}

/// Read the string form of a binding's refusal error, if any.
fn err_text(bound: &BoundPrograms, binding: BindingNumber) -> Option<String> {
    BoundReadsView::from((bound, binding))
        .0
        .err()
        .map(ToString::to_string)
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
    let binder = crate::composition::bind(BindParts {
        lower: MockLower::empty(lower_fixture::real_lower()),
        prepare: lower_fixture::scripted_prepare(
            MockPrepare::default(),
            crate::composition::symbols(Off),
        ),
        catalog,
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .binder();
    let workers = [
        cases::ordinary_worker(o0, b0),
        cases::ordinary_worker(o1, b1),
        cases::ordinary_worker(o2, b2),
        cases::ordinary_worker(o3, b3),
    ];
    let mut words = crate::composition::symbols(Off).layer(&FrozenDictionary::default());
    let bound = binder.bind(
        &loaded,
        BindRequest {
            language: BindLanguage::Unclaimed,
            bindings: &workers,
            kind_words: &[],
        },
        &mut words,
    );
    let undeclared_reads = BoundReadsView::from((&bound, b0))
        .0
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        undeclared_reads.declared.as_ref(),
        &[RelationName::from("unknown-decl".to_owned())]
    );
    assert_eq!(
        BoundInputView::from((&bound, RelationInput::from(0_u32))).0,
        InputSource::Named(RelationName::from("unknown-decl".to_owned()))
    );
    let fs_reads = BoundReadsView::from((&bound, b1))
        .0
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        (fs_reads.filled[0].relation, fs_reads.hosted.as_ref()),
        (
            Relation::FilesystemExecutable,
            &[HostedNumber::from(0_u32)][..]
        )
    );
    let file_reads = BoundReadsView::from((&bound, b2))
        .0
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(file_reads.filled[0].relation, Relation::Function);
    assert_eq!(
        BoundInputView::from((&bound, RelationInput::from(3_u32))).0,
        InputSource::Filled(Relation::Function)
    );
    assert_eq!(
        err_text(&bound, b3).as_deref(),
        Some("comment needs closed project facts")
    );
    assert_eq!(
        BoundInputView::from((&bound, RelationInput::from(4_u32))).0,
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
    assert_eq!(BoundBindingsView::from((&bound, ord)).0, &[b_ok, b_decl]);
    assert_eq!(
        BoundReadsView::from((&bound, b_ok))
            .0
            .unwrap_or_else(|err| panic!("{err}"))
            .tree
            .as_ref(),
        &[TreeNeed::Words]
    );
    assert_eq!(
        BoundEmitView::from((&bound, b_ok))
            .0
            .expect("recorded program metadata")
            .node,
        BoundNodeView::from((&bound, b_ok, StepNumber::from(2_usize)))
            .0
            .expect("recorded program metadata")
    );
    let decl_reads = BoundReadsView::from((&bound, b_decl))
        .0
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        decl_reads.declared.as_ref(),
        &[RelationName::from("undeclared-override".to_owned())]
    );
    assert_eq!(
        BoundInputView::from((&bound, RelationInput::from(0_u32))).0,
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
                        context: ryo_operators::compare::types::LiteralText::from(
                            "expr".to_owned(),
                        ),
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
                        max_line: ryo_operators::compare::types::WholeNumber::from(80_i64),
                        tab_width: ryo_operators::compare::types::WholeNumber::from(4_i64),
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
        BoundReadsView::from((&bound, b0))
            .0
            .unwrap_or_else(|err| panic!("{err}"))
            .tree
            .is_empty()
    );
    assert_eq!(
        BoundReadsView::from((&bound, b1))
            .0
            .unwrap_or_else(|err| panic!("{err}"))
            .tree
            .as_ref(),
        &[TreeNeed::Render]
    );
    assert_eq!(
        BoundReadsView::from((&bound, b2))
            .0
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
        BoundReadsView::from((&bound, b0))
            .0
            .unwrap_or_else(|err| panic!("{err}"))
            .filled
            .is_empty()
    );
    assert!(
        BoundReadsView::from((&bound, b1))
            .0
            .unwrap_or_else(|err| panic!("{err}"))
            .filled
            .is_empty()
    );
    assert_eq!(err_text(&bound, b2).as_deref(), Some("no engine schema"));
    assert_eq!(
        BoundInputView::from((&bound, RelationInput::from(0_u32))).0,
        InputSource::Project(RelationName::from("package-dependency".to_owned()))
    );
    assert_eq!(
        BoundInputView::from((&bound, RelationInput::from(1_u32))).0,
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
    let read_inputs = BoundReadsView::from((&bound, b_slice)).0.expect(
        "FileSlice binding reading a sliced project relation must be accepted, not refused",
    );
    assert!(
        read_inputs.tree.is_empty(),
        "FileSlice binding reading a sliced project relation needs no syntax tree"
    );
    assert_eq!(
        BoundInputView::from((&bound, RelationInput::from(0_u32))).0,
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
    let all_reads = BoundReadsView::from((&bound, b0))
        .0
        .expect("binding succeeds");
    let gate = BoundGateReadsView::from((&bound, b0))
        .0
        .expect("gate_reads succeeds");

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
            crate::graph::relations(Off),
            crate::composition::symbols(kit.clone()),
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
    let mut words = crate::composition::symbols(Off).layer(&FrozenDictionary::default());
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
                refusal: crate::load::errors::RuleRefusal::NoEngineSchema,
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
