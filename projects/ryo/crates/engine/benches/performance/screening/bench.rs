//! engine's screening workload.
use crate::workers::Workers;
use crate::{fake_store::Store, graph, prepare, worker};
use instrumentation::{Instruments, Off};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_engine::answers::interface::{AnswersServicePort, LocationsServicePort};
use ryo_engine::answers::types::{
    AnswerPlace, AnswerWordsIndex, CertifiedLocationContext, RowKeeping,
};
use ryo_engine::screen;
use ryo_engine::screen::concepts::clauses::types::{ClauseBinding, RawClause};
use ryo_engine::screen::concepts::compile::constants::{DOMAIN_EMPTY, NEED_EMPTY};
use ryo_engine::screen::concepts::compile::types::{
    ClauseCollectionInput, ExactProjectionSpec, FactScalarTest, FactSlot, FlagTarget, PatternSlot,
    Polarity, RootIndex, ScopeTag, ScreenDomain, TargetOffer, WitnessProgram,
};
use ryo_engine::screen::concepts::exact::interface::BindingRequirementsServicePort as _;
use ryo_engine::screen::concepts::exact::interface::ExactServicePort;
use ryo_engine::screen::concepts::exact::types::ColumnProvenance;
use ryo_engine::screen::concepts::exact::types::DomainColumnAlignment;
use ryo_engine::screen::concepts::exact::types::FactKeyColumn;
use ryo_engine::screen::concepts::exact::types::LocationColumn;
use ryo_engine::screen::concepts::exact::types::Proof;
use ryo_engine::screen::concepts::exact::types::SourceColumnInfo;
use ryo_engine::screen::concepts::fact_words::interface::{
    FactWordsServicePort, FactWordsSessionServicePort,
};
use ryo_engine::screen::concepts::probe::types::{CompiledWordMatcher, PatternCheck};
use ryo_engine::screen::concepts::rule_clauses::interface::{
    RuleClausesServicePort, WordClausesServicePort,
};
use ryo_engine::screen::concepts::witness_run::types::{
    DomainMemoAnswer, FactSlotStatus, NeedMemoAnswer, PreparedTagProbe, TagSlotTable,
    WitnessEvalState,
};
use ryo_engine::screen::concepts::word_patterns::interface::WordPatternsServicePort as _;
use ryo_engine::screen::concepts::word_patterns::types::{PatternKey, PatternMatch, PatternText};
use ryo_engine::screen::concepts::{
    clause_binding, clauses, compact, compile, cost, exact, fact_words, probe, roots, witness_run,
    word_patterns,
};
use ryo_engine::screen::interface::ScreenFileServicePort;
use ryo_engine::screen::interface::ScreenServicePort;
use ryo_engine::screen::types::{
    Availability, Completeness, DomainDemand, Facts, LocatedNodes, NodeSet, Numbering, Offered,
    ParseRecovery, PositionWords, ProjectionCoverage, RelationOffer, RowsKnown, ScreenLanguage,
    ScreenRequirements, ScreenTarget, ScreenWord,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort as IdentifierTest;
use ryo_language::connection::concepts::vocabulary::types::{SegmentSeparator, Spelling, WordForm};
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::prepare::types::BoundSource;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::TreeForm;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::BoundEmitView;
use ryo_programs::bind::types::BoundPlanView;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::load::types::LinkedLanguage;
use ryo_programs::load::types::Programs;
use ryo_programs::load::types::RelationSupply;
use ryo_programs::load::types::Supply;
use ryo_relations::catalog::types::FactForm;
use ryo_relations::catalog::types::FilledKey;
use ryo_relations::catalog::types::RowScope;
use ryo_relations::catalog::types::TreeCoverage;
use ryo_relations::catalog::types::TreeReading;
use ryo_relations::catalog::types::{Expansions, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{KindVocabulary, LanguageName};
use ryo_replay::ReplayError;
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, CellKind, ColumnName, Count, NameText};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::locate::types::{Line, LineColumn};
use ryo_tree::tree_read::types::{FileColumns, FileSummary, Presence};

/// Compose the logical planner used for fixture admission.
pub(crate) fn build_lower() -> impl LowerServicePort {
    graph::lower_with(
        Off,
        ryo_plan::lower::concepts::canonical::factory::new(Off),
        graph::passes(Off),
        graph::partition(Off),
    )
}
/// Bind loaded symbols and the selected literal policy before the measured pass.
pub(crate) fn build_binder<O, D>(words: O, literals: D) -> impl BindServicePort
where
    O: Words<Instruments = Off>,
    D: Words,
{
    ryo_programs::bind::factory::new(
        build_lower(),
        ryo_operators::prepare::concepts::logical_program::factory::new(Off),
        prepare::preparation(literals, Off),
        ryo_programs::bind::concepts::classification::factory::new(
            graph::relations(Off),
            words.clone(),
            Off,
        ),
        ryo_programs::bind::concepts::binding_merge::factory::new(Off),
        words,
        Off,
    )
}
/// Builds a linked language supplying `function` and `token-link`.
pub(crate) fn bench_linked_language() -> LinkedLanguage {
    let vocab = KindVocabulary {
        language: LanguageName::from("corpus".to_owned()),
        kinds: Vec::new(),
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let sup = |rel| RelationSupply {
        relation: rel,
        supply: Supply::Filled,
    };
    LinkedLanguage {
        vocabulary: vocab,
        supplies: vec![sup(Relation::Function), sup(Relation::TokenLink)],
        declares: Vec::new(),
    }
}

/// Builds one [`RelationOffer`] entry for the corpus language.
const fn offer(relation: Relation, numbered: Numbering) -> RelationOffer {
    let offered = Offered {
        numbered,
        expands: Expansions::Excluded,
        available: Availability::Available,
        absent: Presence::Absent,
    };
    RelationOffer { relation, offered }
}

/// Relation offers advertised by the corpus language for screening.
const SCREEN_OFFERS: [RelationOffer; 2] = [
    offer(Relation::Function, Numbering::Numbered),
    offer(Relation::TokenLink, Numbering::Unnumbered),
];

/// Identifier classifier accepting every non-empty word for word-clause screening.
pub(crate) struct AllIdentifiers;
impl IdentifierTest for AllIdentifiers {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            *slot = if <&str>::from(*text).is_empty() {
                WordForm::NotIdentifier
            } else {
                WordForm::Identifier
            };
        }
    }
}

/// Static identifier classifier reference for screen preparation.
pub(crate) static ALL_IDENTIFIERS: AllIdentifiers = AllIdentifiers;

/// Select the catalog-backed policy for every screening workload.
pub(crate) fn build_exact_service<I>(
    kit: I,
) -> impl ExactServicePort + RuleClausesServicePort + Send + Sync
where
    I: Instruments,
{
    exact::factory::new(graph::relations(Off), graph::operators(Off), kit)
}

/// Builds the production [`ScreenServicePort`] over measuring adapter `kit`.
pub(crate) fn build_screen_service<I, D>(
    dictionaries: D,
    kit: I,
    exact: impl ExactServicePort + Send + Sync,
) -> impl ScreenServicePort
where
    D: Words<Instruments = I>,
    I: Instruments,
{
    screen::factory::new(
        cost::factory::new(compact::factory::new(kit.clone()), Count::from, kit.clone()),
        clause_binding::factory::new(dictionaries, kit.clone()),
        clauses::factory::new(kit.clone()),
        witness_run::factory::new(
            probe::factory::new(kit.clone()),
            fact_words::factory::new(
                word_patterns::factory::new(graph::compare(Off), kit.clone()),
                kit.clone(),
            ),
            kit.clone(),
        ),
        compile::factory::new(
            word_patterns::factory::new(graph::compare(Off), kit.clone()),
            exact,
            ryo_relations::description::factory::new(Off),
            kit.clone(),
        ),
        roots::factory::new(kit.clone()),
        kit,
    )
}

/// Returns the static kind and field name arrays for `bench_screen_language`.
pub(crate) fn screen_vocab() -> ([NameText<'static>; 3], [NameText<'static>; 1]) {
    (
        [
            NameText::from("root"),
            NameText::from("expr"),
            NameText::from("ident"),
        ],
        [NameText::from("")],
    )
}

/// Builds a [`ScreenLanguage`] describing the corpus language for `ScreenServicePort`.
pub(crate) fn bench_screen_language<'a>(
    kinds: &'a [NameText<'static>],
    fields: &'a [NameText<'static>],
) -> ScreenLanguage<'a> {
    ScreenLanguage {
        language: LanguageNumber::from(0),
        kinds,
        fields,
        word_columns: &[],
        relations: &SCREEN_OFFERS,
    }
}

/// Bind both the pricing policy and screen to the measuring worker before preparation.
pub(crate) fn bind_screen<I, D, O, T, A, Prefix>(
    workers: Workers<I, D, O, T, A, Prefix>,
) -> (impl ScreenServicePort, O, T)
where
    I: Instruments,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
{
    let exact = build_exact_service(workers.kit.clone());
    let screen = build_screen_service(workers.dictionaries, workers.kit, exact);
    (screen, workers.unmeasured, workers.trees)
}

/// Compare the borrowed worker view to the known five positions and two links of the fixture.
pub(crate) fn verify_corpus_file(file: &impl ScreenFileServicePort) -> Result<(), ReplayError> {
    let summary = FileSummary::from(file.tree());
    let complete = ProjectionCoverage::Complete;
    if summary.elements != Count::from(5_usize)
        || summary.nodes != Count::from(2_usize)
        || file.source() != ByteSlice::from(b"target alpha beta gamma".as_slice())
        || file.path() != SourcePath::from("src/mod_0000.src")
        || file.parse() != ParseRecovery::Whole
        || file.complete()
            != (Completeness {
                kinds: complete,
                fields: complete,
                words: complete,
            })
        || !file.field_words().is_empty()
        || !file.read_in_part().is_empty()
        || file.projection_domain(
            BindingNumber(Count::from(0_usize)),
            FrontierPlace {
                rule: RuleOrdinal::from(0_u32),
                input: InputNumber::from(0_usize),
            },
        ) != DomainDemand::Unneeded
    {
        return Err(ReplayError::new(
            "three-token worker view does not match its source",
        ));
    }
    let PositionWords::Projected([_, _, target, alpha, beta]) = file.words() else {
        return Err(ReplayError::new(
            "missing words for two nodes and three tokens",
        ));
    };
    verify_predicates(file, *target, *alpha)?;
    for (word, bytes) in [
        (*target, b"target".as_slice()),
        (*alpha, b"alpha".as_slice()),
        (*beta, b"beta".as_slice()),
    ] {
        if file.word_text(word).as_ref() != bytes {
            return Err(ReplayError::new(
                "projected word differs from the token spelling",
            ));
        }
    }
    for (relation, expected) in [
        (Relation::Function, 3_usize),
        (Relation::TokenLink, 2),
        (Relation::Comment, 0),
    ] {
        let Facts::Rows(reader) = file.facts(relation) else {
            return Err(ReplayError::new("missing fixture relation"));
        };
        let known = if expected == 0 {
            RowsKnown::NoRows
        } else {
            RowsKnown::Rows
        };
        if usize::from(reader.rows()) != expected || file.rows_known(relation) != known {
            return Err(ReplayError::new("fixture relation cardinality mismatch"));
        }
    }
    let Facts::Rows(mut cells) = file.word_column(Relation::Function, ColumnNumber::from(1_u32))
    else {
        return Err(ReplayError::new("function names unavailable"));
    };
    if cells.position(|word| word == ScreenWord::Known(*alpha)) != Some(1) {
        return Err(ReplayError::new(
            "name scan must stop at alpha, the second function",
        ));
    }
    Ok(())
}
/// Check fixture expectations on a separate instance outside the measured screen pass.
pub(crate) fn verify_exact_analysis<E>(
    exact: &E,
    programs: &Programs,
    bound: &BoundPrograms,
) -> Result<(), ReplayError>
where
    E: ExactServicePort + RuleClausesServicePort,
{
    let binding = BindingNumber(Count::from(0_usize));
    let plan = BoundPlanView::from(bound).0;
    let node = BoundEmitView::from((bound, binding))
        .0
        .map_err(|error| ReplayError::new(format!("missing fixture emit: {error:?}")))?
        .node;
    let function = Relation::Function;
    let form = exact.fact_form(function);
    if exact.scope_of(function) != RowScope::File
        || !matches!(
            form,
            FactForm::Filled {
                key: FilledKey::Unique(_),
                ..
            }
        )
        || exact.key_column_for(function, form) != FactKeyColumn::Indexed(ColumnNumber::from(0_u32))
        || exact.covers_own_tree(Relation::SyntaxTree, Expansions::Excluded)
            != TreeCoverage::OwnTree
        || exact.tree_reading(Relation::SyntaxTree) != TreeReading::Nodes
        || exact.operator_name(PreparedNode::from((plan, node)).call) != OperatorName::Project
    {
        return Err(ReplayError::new(
            "screen fixture relation metadata mismatch",
        ));
    }
    let admitted = [ClauseBinding {
        rule: RuleOrdinal::from(0_u32),
        binding,
    }];
    let requirements = ScreenRequirements::for_programs(programs);
    let derived = E::Requirements::from((exact, &ALL_IDENTIFIERS)).derive_binding_requirements(
        programs,
        &requirements,
        bound,
        &admitted,
        ScreenTarget::Unclaimed,
    );
    if derived.entries.len() != 1
        || derived.entries.first().map(|entry| entry.binding) != Some(binding)
        || usize::from(derived.insertions) != 1
    {
        return Err(ReplayError::new(
            "screen fixture must derive one fresh binding",
        ));
    }
    let source = BoundSource::Catalog {
        relation: function,
        slot: Count::from(0_usize),
    };
    let name = ColumnNumber::from(1_u32);
    let input = InputNumber::from(0_usize);
    let offers = FxHashMap::default();
    if exact.find_source_column(plan, &source, &ColumnName::from("name".to_owned()))
        != Proof::Proven(SourceColumnInfo {
            column: name,
            kind: CellKind::Symbol,
        })
        || exact.input_column_kind(plan, &source, name) != Proof::Proven(CellKind::Symbol)
        || exact.trace_column_provenance(plan, node, input, name, &offers)
            != (ColumnProvenance::FactColumn {
                relation: function,
                column: name,
            })
        || exact.domain_column_alignment(
            plan,
            node,
            input,
            name,
            ColumnNumber::from(0_u32),
            &offers,
        ) != DomainColumnAlignment::Different
    {
        return Err(ReplayError::new("function.name must trace to the catalog"));
    }
    verify_rule_clause_contracts(exact, plan, node, &offers)?;
    verify_projections(exact, plan, node)
}

/// Verifies rule-clause collection and spelled/ends-with last-segment clause derivation.
fn verify_rule_clause_contracts<E>(
    exact: &E,
    plan: &PreparedProgram,
    node: PlanNodeId,
    offers: &FxHashMap<Relation, TargetOffer>,
) -> Result<(), ReplayError>
where
    E: ExactServicePort + RuleClausesServicePort,
{
    let dict_svc = worker::dictionaries(Off);
    let mut dict = dict_svc.layer(&FrozenDictionary::default());
    let _absent = dict_svc.reserve(&mut dict, TextBytes::from(b"".as_slice()));
    let pat_star_dot = dict_svc.reserve(&mut dict, TextBytes::from(b"*.target".as_slice()));
    let pat_ends_dot = dict_svc.reserve(&mut dict, TextBytes::from(b".target".as_slice()));
    let frozen = dict_svc.freeze(dict);
    let clause_ctx = ClauseCollectionInput {
        plan,
        symbols: &frozen,
        offers,
        word_columns: &[],
    };
    let collected = RuleClausesServicePort::collect_rule_clauses(
        exact,
        clause_ctx,
        node,
        &mut FxHashMap::default(),
        &mut FxHashSet::default(),
    );
    let dot = SegmentSeparator::DOT;
    let spelled = Option::<RawClause>::from(WordClausesServicePort::plain_spelled_clause(
        exact,
        &frozen,
        &[pat_star_dot],
        Spelling::LastSegment(dot),
    ));
    let ended = Option::<RawClause>::from(WordClausesServicePort::ends_with_last_segment_clause(
        exact,
        &frozen,
        &[pat_ends_dot],
        dot,
    ));
    if collected.shape.items.len() > 16 || spelled.is_none() || ended.is_none() {
        return Err(ReplayError::new(
            "last-segment clause derivation failed on exact literal suffix",
        ));
    }
    Ok(())
}

/// Apply the fixture projection to a tree row with the same location ordinals as a function.
fn verify_projections(
    exact: &impl ExactServicePort,
    plan: &PreparedProgram,
    node: PlanNodeId,
) -> Result<(), ReplayError> {
    let program = WitnessProgram::empty();
    let tree = BoundSource::Tree {
        relation: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: [0_u32, 1, 3, 4].map(ColumnNumber::from).into(),
    };
    let Proof::Proven(row) = exact.source_exact_row(&tree, DOMAIN_EMPTY, &program) else {
        return Err(ReplayError::new("tree input must have exact provenance"));
    };
    let projection = ExactProjectionSpec {
        node,
        kept_input: InputNumber::from(0_usize),
        parent_row: &row,
        out_domain: DOMAIN_EMPTY,
        guard: NEED_EMPTY,
        extra_facts: Box::new([]),
        require_node_id: Presence::Present,
    };
    let expected = [
        LocationColumn::Node,
        LocationColumn::File,
        LocationColumn::Span,
    ];
    for result in [
        exact.propagate_exact_row(plan, node, DOMAIN_EMPTY, &[&row]),
        exact.project_exact_from_input(plan, projection),
        exact.project_exact_same_node(
            plan,
            node,
            [&row, &row],
            DOMAIN_EMPTY,
            NEED_EMPTY,
            Box::new([]),
        ),
    ] {
        let Proof::Proven(projected) = result else {
            return Err(ReplayError::new("function projection lost node identity"));
        };
        let Proof::Proven(certificate) =
            exact.build_certificate(&program, RootIndex(0_usize), &projected)
        else {
            return Err(ReplayError::new(
                "location projection must produce a certificate",
            ));
        };
        if certificate.columns.as_ref() != expected
            || certificate.nodes != DOMAIN_EMPTY
            || !certificate.facts.is_empty()
        {
            return Err(ReplayError::new("screen fixture certificate mismatch"));
        }
    }
    Ok(())
}

/// Missing facts and pattern slots must leave the file eligible. The same
/// cache must still distinguish a matching word from a nonmatching one.
fn verify_predicates(
    file: &impl ScreenFileServicePort,
    target: TextId,
    alpha: TextId,
) -> Result<(), ReplayError> {
    let patterns = word_patterns::factory::new(graph::compare(Off), Off);
    let pattern = patterns.compile(&PatternKey::Regex(PatternText("^target$".into())));
    let program = WitnessProgram::empty();
    let polarity = Polarity::Positive;
    let slot = FactSlot(0);
    let column = ColumnNumber::from(0);
    let pattern_slot = PatternSlot::default();
    if patterns.match_bytes_direct(
        &program,
        pattern_slot,
        TextBytes::from(b"target".as_slice()),
        polarity,
    ) != PatternMatch::Unknown
    {
        return Err(ReplayError::new("an absent predicate produced a decision"));
    }
    let worker = fact_words::factory::new(patterns, Off);
    let session = fact_session(&worker, file);
    let mut eval = WitnessEvalState::default();
    let check = PatternCheck {
        slot: pattern_slot,
        polarity,
    };
    let domain = session.eval_fact_domain(
        &program,
        &ScreenDomain::Fact { slot, filter: None },
        &mut eval,
    );
    if session.probe_fact_exists(&program, slot, &mut eval) != FactSlotStatus::Unknown
        || session.eval_fact_column_scalar(
            &program,
            slot,
            column,
            FactScalarTest::Flag(FlagTarget::True),
        ) != NeedMemoAnswer::MayHold
        || !matches!(domain, DomainMemoAnswer::Unconstrained)
        || session.eval_syntax_matches(&program, pattern_slot, polarity, &mut eval)
            != NeedMemoAnswer::MayHold
        || FactWordsSessionServicePort::evaluate(&session, &program, slot, column, check, &mut eval)
            != NeedMemoAnswer::MayHold
    {
        return Err(ReplayError::new(
            "missing facts or predicates rejected a file",
        ));
    }
    let mut cache = TagSlotTable::default();
    let prepared = PreparedTagProbe::from((&mut cache, ScopeTag(1), Count::from(0_usize)));
    for (word, expected) in [
        (target, PatternMatch::Matches),
        (alpha, PatternMatch::Misses),
        (target, PatternMatch::Matches),
    ] {
        let matcher = CompiledWordMatcher {
            prepared,
            polarity,
            pattern: &pattern,
        };
        if session.match_compiled_word_in_cache(matcher, word, &mut cache) != expected {
            return Err(ReplayError::new(
                "cached pattern decision disagrees with the token",
            ));
        }
    }
    Ok(())
}
/// Borrow the selected policy for exactly this file.
fn fact_session<'a, S, F>(worker: &'a S, file: &'a F) -> S::Session<'a, F>
where
    S: FactWordsServicePort,
    F: ScreenFileServicePort,
{
    S::Session::from((worker, file))
}

/// Publishes certified witness positions via [`LocationsServicePort::publish_locations`]
/// and verifies exact row count.
pub(crate) fn publish_certified_screen_locations(
    located: LocatedNodes<'_>,
    tree: &FileColumns,
    path: &str,
) -> Result<(), ReplayError> {
    let answers_svc = ryo_engine::answers::factory::new(Off);
    let mut runner = worker::runner(Store::default(), Off);
    let mut words = AnswerWordsIndex::default();
    let paths = [SourcePath::from(path)];
    let mut locate = |_span: ByteSpan| AnswerPlace {
        line: Line::from(1_u32),
        column: LineColumn::from(1_u32),
    };
    let expected_rows = NodeSet::from(located).into_iter().count();
    let ctx = CertifiedLocationContext {
        located,
        subject: ColumnNumber::from(0_u32),
        keys: &[],
        rows: RowKeeping::EveryRow,
        file: FileId::from(0_u32),
        paths: &paths,
        tree,
    };
    let published =
        publish_with_locations(&answers_svc, &mut runner, &mut locate, &mut words, &ctx)?;
    if usize::from(published.rows()) != expected_rows {
        return Err(ReplayError::new(
            "certified location publication row count mismatched located nodes",
        ));
    }
    Ok(())
}

/// Opens a [`LocationsServicePort`] handle over generic `AnswersServicePort`.
fn publish_with_locations<A, R, L>(
    answers: &A,
    runner: &mut R,
    locate: &mut L,
    words: &mut AnswerWordsIndex,
    ctx: &CertifiedLocationContext<'_>,
) -> Result<<Store as WorkerTablesServicePort>::Answers, ReplayError>
where
    A: AnswersServicePort,
    R: RunServicePort<Store>,
    L: FnMut(ByteSpan) -> AnswerPlace,
{
    let mut locations = A::Locations::<'_, Store, R, L>::from((answers, runner, locate));
    LocationsServicePort::publish_locations(&mut locations, words, ctx)
        .map_err(|err| ReplayError::new(format!("certified location publication failed: {err:?}")))
}
