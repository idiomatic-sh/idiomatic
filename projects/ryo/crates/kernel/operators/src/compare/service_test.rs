//! Comprehensive unit and integration tests for Stage-2 comparison and Stage-1 extraction.

use super::concepts::compare_compiler::factory as compare_compiler_factory;
use super::concepts::compare_executor::factory as compare_executor_factory;
use super::concepts::compare_executor::interface::CompareExecutorServicePort as _;
use super::errors::ExecError;
use super::factory as compare_factory;
use super::interface::CompareServicePort;
use super::schema::{
    CompiledExtractSpec, EvalCell, EvalHit, EvalProgram, EvalRow, ExtractedRow, HitSpan,
    RelationSet,
};
use crate::direct_match::concepts::compiler::factory as direct_compiler_factory;
use crate::direct_match::concepts::evaluator::interface::{
    EvalStreamInput, EvaluatorServicePort, EvaluatorStreamServicePort as _, ExtractStreamInput,
    StreamTarget,
};
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::vm_ir::schema::SourceBytes;
use crate::direct_match::schema::{DirectHit, DirectProgram, FileContext, RuleOrdinal};
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirective,
    ScopedDirectiveList, SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList,
    TokenKindMasks, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::{
    ProviderIdentity, TreeSessionContext,
};
use ryo_language::walk::concepts::token_collector::factory as token_collector_factory;
use ryo_language::walk::concepts::token_collector::interface::TokenCollectorServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, ByteSpan, Count, DirectiveSupport, EscapeIntroducers,
    FieldCode, Flag, KindBits, NameText, Offset, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::compare_plan::types::{
    CompareCellType, ComparePlan, QueryPlan, RelationColumnSchema, RelationSchema,
};
use ryo_plan::query_builder::errors::QueryBuildError;
use ryo_plan::query_builder::interface::QueryBuilderServicePort;
use ryo_plan::query_builder::schema::{
    CompareBindingSpec, CompareClauseSpec, CompareDistinctSpec, CompareEmitFieldSpec,
    ComparePredSpec, CompareValueExpr,
};
use ryo_plan::query_builder::schema::{MatchQueryStage, MultiQuerySpec};
use ryo_plan::query_builder::types::FactComparison;
use ryo_plan::query_builder::types::OrderComparison;
use ryo_relations::description::types::{
    FieldWord, KindVocabulary, KindWord, LanguageName, MultiValuedFields, SyntaxPropertyMask,
    WordText,
};

mod end_to_end;
mod extract_eval;
mod regressions;
mod regressions_round3;

fn check(service: &impl CompareServicePort) {
    let prog = service.compile(&[]).expect("empty plan compiles");
    let hits = service.execute(&prog, &[]).expect("empty program executes");
    assert!(hits.0.is_empty());
}

pub(self) fn make_compare_service() -> impl CompareServicePort {
    compare_factory::new(
        direct_compiler_factory::new(Off),
        compare_compiler_factory::new(
            ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(Off),
            Off,
        ),
        compare_executor_factory::new(Off),
        Off,
    )
}

#[test]
fn compare_service_contract_smoke() {
    check(&make_compare_service());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(self) struct ExecStats {
    pub(self) subquery_builds: usize,
    pub(self) key_probes: usize,
    pub(self) bucket_probes: usize,
}

pub(self) fn execute_program_with_stats(
    program: &EvalProgram,
    tables: &[RelationSet],
) -> Result<(Vec<EvalHit>, ExecStats), ExecError> {
    let outcome = compare_executor_factory::new(Off).execute_program_with_stats(program, tables)?;
    Ok((
        outcome.hits,
        ExecStats {
            subquery_builds: outcome.subquery_builds.0,
            key_probes: outcome.key_probes.0,
            bucket_probes: outcome.bucket_probes.0,
        },
    ))
}

pub(self) fn eval_direct_hits<E, T>(
    eval: &E,
    tree: &T,
    program: &DirectProgram,
    file: FileContext<'_>,
    source: SourceBytes<'_>,
    hits: &mut MatchedHits<T::Node>,
) -> Result<Vec<DirectHit>, WalkError>
where
    E: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    let mut collected = Vec::new();
    let outcome = {
        let mut on_hits = |chunk: &[DirectHit]| -> Result<(), WalkError> {
            collected.extend_from_slice(chunk);
            Ok(())
        };
        let stream = E::Stream::from((
            eval,
            tree,
            StreamTarget::Evaluate(EvalStreamInput {
                program,
                file,
                source,
            }),
            &mut on_hits,
        ));
        stream.finish_eval(hits)?
    };
    collected.extend(outcome.hits);
    Ok(collected)
}

pub(self) fn extract_direct_rows<E, T>(
    eval: &E,
    tree: &T,
    program: &DirectProgram,
    specs: &[CompiledExtractSpec],
    file: FileContext<'_>,
    source: SourceBytes<'_>,
    hits: &mut MatchedHits<T::Node>,
) -> Result<Vec<ExtractedRow>, WalkError>
where
    E: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    let mut on_hits = |_: &[DirectHit]| -> Result<(), WalkError> { Ok(()) };
    let stream = E::Stream::from((
        eval,
        tree,
        StreamTarget::Extract(ExtractStreamInput {
            program,
            specs,
            file,
            source,
        }),
        &mut on_hits,
    ));
    stream.finish_extract(hits).map(|rows| rows.0)
}

fn sample_vocab() -> KindVocabulary {
    KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from("program".to_owned())],
        language: LanguageName::from("generic".to_owned()),
        kinds: ["program", "fn_def", "ident", "block"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: ["", "name", "body"]
            .map(|word| FieldWord::from(word.to_owned()))
            .to_vec(),
        fixed: Vec::new(),
    }
}

fn col_schema(name: &str, cell_type: CompareCellType) -> RelationColumnSchema {
    RelationColumnSchema {
        name: WordText::from(name),
        cell_type,
    }
}

fn rel_schema(name: &str, cols: &[(&str, CompareCellType)]) -> RelationSchema {
    RelationSchema {
        name: WordText::from(name),
        columns: cols
            .iter()
            .map(|(col_name, cell_type)| col_schema(col_name, *cell_type))
            .collect(),
    }
}

fn test_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::ScopedAttributes,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    }
}

pub(self) fn make_query_builder() -> impl QueryBuilderServicePort {
    let pat = ryo_plan::pattern_lower::factory::new(
        ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
        Off,
    );
    let cmp = ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(Off);
    let core = ryo_plan::query_builder::concepts::builder::factory::new(pat, cmp, Off);
    ryo_plan::query_builder::factory::new(core, Off)
}

pub(self) fn try_plan_query(
    spec: &MultiQuerySpec,
    schemas: &[RelationSchema],
) -> Result<QueryPlan, QueryBuildError> {
    let builder = make_query_builder();
    let vocab = sample_vocab();
    builder.build_query(spec, &vocab, Count(4_usize), schemas, test_caps())
}

pub(self) fn plan_query(spec: &MultiQuerySpec, schemas: &[RelationSchema]) -> QueryPlan {
    try_plan_query(spec, schemas).expect("multi-stage query plans cleanly")
}

pub(self) fn try_plan_compare(
    clause: CompareClauseSpec,
    schemas: &[RelationSchema],
) -> Result<ComparePlan, QueryBuildError> {
    let spec = MultiQuerySpec {
        match_query: MatchQueryStage::Absent,
        extracts: Vec::new(),
        compares: vec![clause],
    };
    try_plan_query(&spec, schemas).map(|plan| plan.compare_plan)
}

pub(self) fn plan_compare(clause: CompareClauseSpec, schemas: &[RelationSchema]) -> ComparePlan {
    try_plan_compare(clause, schemas).expect("compare query plans cleanly")
}

pub(self) const fn cmp_pred(
    left: CompareValueExpr,
    comparison: FactComparison,
    right: CompareValueExpr,
) -> ComparePredSpec {
    ComparePredSpec::Compare {
        left,
        comparison,
        right,
    }
}

pub(self) fn emit_field(name: &str, expr: CompareValueExpr) -> CompareEmitFieldSpec {
    CompareEmitFieldSpec {
        name: name.into(),
        expr,
    }
}

fn row(cells: Vec<EvalCell>) -> EvalRow {
    EvalRow {
        cells: cells.into_boxed_slice(),
    }
}

fn text(val: &str) -> EvalCell {
    EvalCell::Text(Box::from(val))
}

fn file_cell(val: &str) -> EvalCell {
    EvalCell::File(Box::from(val))
}

fn span_cell(file: &str, start: u32, end: u32) -> EvalCell {
    EvalCell::Span {
        file: Box::from(file),
        start: Offset(start),
        end: Offset(end),
    }
}

fn table(name: &str, cols: &[&str], rows: Vec<EvalRow>) -> RelationSet {
    RelationSet {
        name: Box::from(name),
        columns: cols.iter().map(|col| Box::from(*col)).collect(),
        rows,
    }
}

#[test]
fn cross_file_duplicate_body_equi_join_and_determinism() {
    let schemas = [rel_schema(
        "funcs",
        &[
            ("file", CompareCellType::File),
            ("name", CompareCellType::Text),
            ("body", CompareCellType::Text),
            ("loc", CompareCellType::Span),
        ],
    )];
    let mut clause = CompareClauseSpec::clause(
        vec![
            CompareBindingSpec::bind("left", "funcs"),
            CompareBindingSpec::bind("right", "funcs"),
        ],
        ComparePredSpec::conjunction(
            ComparePredSpec::eq(
                CompareValueExpr::col("left", "body"),
                CompareValueExpr::col("right", "body"),
            ),
            cmp_pred(
                CompareValueExpr::col("left", "file"),
                FactComparison::Less,
                CompareValueExpr::col("right", "file"),
            ),
        ),
        "left",
        "loc",
    );
    clause.compare_fields.push(emit_field(
        "other_file",
        CompareValueExpr::col("right", "file"),
    ));
    clause.compare_fields.push(emit_field(
        "other_name",
        CompareValueExpr::col("right", "name"),
    ));
    let plan = plan_compare(clause, &schemas);
    let svc = make_compare_service();
    let prog = svc.compile(&[plan]).expect("compile equi-join");

    let base_rows = vec![
        row(vec![
            file_cell("src/a.rs"),
            text("f1"),
            text("{ x + 1 }"),
            span_cell("src/a.rs", 10_u32, 25_u32),
        ]),
        row(vec![
            file_cell("src/b.rs"),
            text("f2"),
            text("{ x + 1 }"),
            span_cell("src/b.rs", 30_u32, 45_u32),
        ]),
        row(vec![
            file_cell("src/c.rs"),
            text("f3"),
            text("{ x + 1 }"),
            span_cell("src/c.rs", 50_u32, 65_u32),
        ]),
        row(vec![
            file_cell("src/d.rs"),
            text("unique"),
            text("{ y * 2 }"),
            span_cell("src/d.rs", 0_u32, 12_u32),
        ]),
    ];
    let baseline = svc
        .execute(
            &prog,
            &[table(
                "funcs",
                &["file", "name", "body", "loc"],
                base_rows.clone(),
            )],
        )
        .expect("execute baseline")
        .0;
    assert_eq!(
        baseline.len(),
        3_usize,
        "three ordered duplicate pairs (a<b, a<c, b<c)"
    );
    assert_eq!(
        baseline[0].file.as_ref(),
        "src/a.rs",
        "first sorted hit is src/a.rs"
    );
    assert_eq!(
        baseline[0].span,
        HitSpan::Range(ByteSpan {
            start: Offset(10_u32),
            end: Offset(25_u32)
        }),
        "span preserved from anchor"
    );
    assert_eq!(baseline[0].rule, RuleOrdinal(0_usize), "rule ordinal 0");

    // Reverse and rotate input rows — output MUST be bit-for-bit identical!
    let mut rev_rows = base_rows.clone();
    rev_rows.reverse();
    let rev_hits = svc
        .execute(
            &prog,
            &[table("funcs", &["file", "name", "body", "loc"], rev_rows)],
        )
        .expect("execute reversed")
        .0;
    assert_eq!(
        rev_hits, baseline,
        "reversed input produces identical sorted output"
    );

    let mut rot_rows = base_rows;
    rot_rows.rotate_left(2_usize);
    let rot_hits = svc
        .execute(
            &prog,
            &[table("funcs", &["file", "name", "body", "loc"], rot_rows)],
        )
        .expect("execute rotated")
        .0;
    assert_eq!(
        rot_hits, baseline,
        "rotated input produces identical sorted output"
    );
}

#[test]
fn cross_file_not_exists_antijoin_and_exists_semijoin() {
    let schemas = [
        rel_schema(
            "exports",
            &[
                ("file", CompareCellType::File),
                ("sym", CompareCellType::Text),
            ],
        ),
        rel_schema(
            "imports",
            &[
                ("file", CompareCellType::File),
                ("sym", CompareCellType::Text),
            ],
        ),
    ];
    let mut clause = CompareClauseSpec::clause(
        vec![CompareBindingSpec::bind("exp", "exports")],
        ComparePredSpec::not_exists(
            CompareBindingSpec::bind("imp", "imports"),
            ComparePredSpec::eq(
                CompareValueExpr::col("imp", "sym"),
                CompareValueExpr::col("exp", "sym"),
            ),
        ),
        "exp",
        "file",
    );
    clause.compare_fields.push(emit_field(
        "missing_sym",
        CompareValueExpr::col("exp", "sym"),
    ));
    let plan = plan_compare(clause, &schemas);
    let svc = make_compare_service();
    let prog = svc.compile(&[plan]).expect("compile antijoin");

    let tables = [
        table(
            "exports",
            &["file", "sym"],
            vec![
                row(vec![file_cell("a.ts"), text("used_fn")]),
                row(vec![file_cell("b.ts"), text("orphan_fn")]),
                row(vec![file_cell("c.ts"), text("dead_fn")]),
            ],
        ),
        table(
            "imports",
            &["file", "sym"],
            vec![row(vec![file_cell("app.ts"), text("used_fn")])],
        ),
    ];
    let hits = svc.execute(&prog, &tables).expect("execute antijoin").0;
    assert_eq!(hits.len(), 2_usize, "two unused exports");
    assert_eq!(hits[0].file.as_ref(), "b.ts", "first orphan");
    assert_eq!(hits[0].span, HitSpan::FileOnly, "file-only span");
    assert_eq!(hits[1].file.as_ref(), "c.ts", "second orphan");
}

#[test]
fn cross_file_group_count_exact_zero_greater_and_distinct() {
    let schemas = [
        rel_schema(
            "decls",
            &[
                ("file", CompareCellType::File),
                ("name", CompareCellType::Text),
            ],
        ),
        rel_schema(
            "uses",
            &[
                ("file", CompareCellType::File),
                ("target", CompareCellType::Text),
            ],
        ),
    ];
    let count_clause =
        |distinct: CompareDistinctSpec, op: OrderComparison, rhs: i64| -> CompareClauseSpec {
            CompareClauseSpec::clause(
                vec![CompareBindingSpec::bind("d", "decls")],
                ComparePredSpec::count(
                    CompareBindingSpec::bind("u", "uses"),
                    distinct,
                    ComparePredSpec::eq(
                        CompareValueExpr::col("u", "target"),
                        CompareValueExpr::col("d", "name"),
                    ),
                    op,
                    CompareValueExpr::int(rhs),
                ),
                "d",
                "file",
            )
        };

    let svc = make_compare_service();
    let prog = svc
        .compile(&[
            plan_compare(
                count_clause(CompareDistinctSpec::AllRows, OrderComparison::Equal, 1),
                &schemas,
            ),
            plan_compare(
                count_clause(CompareDistinctSpec::AllRows, OrderComparison::Greater, 3),
                &schemas,
            ),
            plan_compare(
                count_clause(CompareDistinctSpec::AllRows, OrderComparison::Equal, 0),
                &schemas,
            ),
            plan_compare(
                count_clause(
                    CompareDistinctSpec::DistinctColumn("file".into()),
                    OrderComparison::Equal,
                    2,
                ),
                &schemas,
            ),
        ])
        .expect("compile group-count rules");

    let tables = [
        table(
            "decls",
            &["file", "name"],
            vec![
                row(vec![file_cell("zero.rs"), text("zero")]),
                row(vec![file_cell("one.rs"), text("one")]),
                row(vec![file_cell("hot.rs"), text("hot")]),
            ],
        ),
        table(
            "uses",
            &["file", "target"],
            vec![
                row(vec![file_cell("u1.rs"), text("one")]),
                row(vec![file_cell("u1.rs"), text("hot")]),
                row(vec![file_cell("u1.rs"), text("hot")]),
                row(vec![file_cell("u2.rs"), text("hot")]),
                row(vec![file_cell("u2.rs"), text("hot")]),
            ],
        ),
    ];
    let hits = svc.execute(&prog, &tables).expect("execute group-counts").0;
    assert_eq!(hits.len(), 4_usize, "one hit per count rule");
    assert_eq!(
        (hits[0].rule, hits[0].file.as_ref()),
        (RuleOrdinal(0_usize), "one.rs"),
        "count = 1"
    );
    assert_eq!(
        (hits[1].rule, hits[1].file.as_ref()),
        (RuleOrdinal(1_usize), "hot.rs"),
        "count > 3"
    );
    assert_eq!(
        (hits[2].rule, hits[2].file.as_ref()),
        (RuleOrdinal(2_usize), "zero.rs"),
        "count = 0"
    );
    assert_eq!(
        (hits[3].rule, hits[3].file.as_ref()),
        (RuleOrdinal(3_usize), "hot.rs"),
        "distinct file count = 2"
    );
}

/// Minimal synthetic tree provider for verifying end-to-end Stage-1 `extract_rows` -> Stage-2 `compare`.
struct MiniProvider {
    nodes: Vec<(NodeFacts, Vec<usize>)>,
    directives: Vec<ScopedDirective>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(self) struct MiniNodeId(pub(self) usize);

#[derive(Default)]
struct MiniStorage;

struct MiniWalk<'a, T, V>(&'a T, &'a mut V);

impl<'a, T, V> From<(&'a T, &'a mut V)> for MiniWalk<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<MiniNodeId>> PreorderWalkServicePort
    for MiniWalk<'_, MiniTree<'_>, V>
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = vec![(MiniNodeId(0_usize), false)];
        while let Some((node, leaving)) = stack.pop() {
            if leaving {
                self.1.leave(node);
                continue;
            }
            let Some((facts, children)) = self.0.0.nodes.get(node.0) else {
                continue;
            };
            let is_leaf = children.is_empty();
            match self.1.interest(facts.kind) {
                NodeInterest::SkipSubtree => {}
                NodeInterest::DescendOnly => {
                    for &child in children.iter().rev() {
                        stack.push((MiniNodeId(child), false));
                    }
                }
                NodeInterest::Visit if is_leaf => {
                    self.1.visit_leaf(node, *facts)?;
                }
                NodeInterest::AncestorsOnly if is_leaf => {}
                NodeInterest::Visit | NodeInterest::AncestorsOnly => {
                    if self.1.enter(node, *facts)? != WalkDecision::SkipSubtree && !is_leaf {
                        stack.push((node, true));
                        for &child in children.iter().rev() {
                            stack.push((MiniNodeId(child), false));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

struct MiniTree<'a>(&'a MiniProvider);

impl SyntaxTreeServicePort for MiniTree<'_> {
    type Node = MiniNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = MiniWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        MiniNodeId(0_usize)
    }
    fn node(&self, node: Self::Node) -> NodeFacts {
        self.0.nodes.get(node.0).map_or(
            NodeFacts {
                kind: KindBits(0_u16),
                field: FieldCode(0_u16),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0_u32),
                    end: Offset(0_u32),
                },
            },
            |(facts, _)| *facts,
        )
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        let leaf = self
            .0
            .nodes
            .get(node.0)
            .is_some_and(|(_, kids)| kids.is_empty());
        if leaf { Flag::Raised } else { Flag::Lowered }
    }
    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }
    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        if let Some((_, kids)) = self.0.nodes.get(node.0) {
            out.0.extend(kids.iter().copied().map(MiniNodeId));
        }
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        if let Some((_, kids)) = self.0.nodes.get(node.0) {
            for &child in kids {
                if self
                    .0
                    .nodes
                    .get(child)
                    .is_some_and(|(facts, _)| facts.field == field)
                {
                    out.0.push(MiniNodeId(child));
                }
            }
        }
    }
    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Multiple
    }
    fn tokens(&self, _node: Self::Node, _sel: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn fact(&self, _node: Self::Node, _prop: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn fact_bytes(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn token_fact(
        &self,
        _owner: Self::Node,
        _tok: SyntaxToken,
        _prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        out.0.extend(self.0.directives.iter().cloned());
    }
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut NodeList<Self::Node>) {}
    fn flow_region(&self, _node: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        TokenCollectorServicePort::collect_span_tokens(
            &token_collector_factory::new(Off, self),
            node,
            selection,
            out,
        );
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        TokenCollectorServicePort::collect_file_tokens(
            &token_collector_factory::new(Off, self),
            selection,
            out,
        );
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }
}

struct MiniSession<'a, C>(&'a MiniProvider, &'a mut C);

impl<'a, C> From<(&'a MiniProvider, TreeSessionContext<'a, C, MiniStorage>)>
    for MiniSession<'a, C>
{
    fn from((provider, ctx): (&'a MiniProvider, TreeSessionContext<'a, C, MiniStorage>)) -> Self {
        Self(provider, ctx.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for MiniSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = MiniTree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for MiniProvider {
    type Storage = MiniStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = MiniSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        MiniStorage
    }
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from("compare-mini-test-provider")
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        test_caps()
    }
}
