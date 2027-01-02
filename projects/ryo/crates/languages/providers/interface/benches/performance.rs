//! Register language interface replays covering lexical scope, decoded values,
//! kind index collection, and vocabulary projection.

use ryo_language::author::concepts::decoded;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::concepts::decoded::types::{FloatBits, FloatBuffer, Text};
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_language::author::concepts::kind_index;
use ryo_language::author::concepts::kind_index::interface::KindIndexServicePort;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary;
use ryo_language::connection::concepts::vocabulary::interface::VocabularyServicePort;
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, WalkKinds, WalkVocabulary,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::flat_preorder;
use ryo_language::walk::concepts::flat_preorder::interface::{
    FlatPreorderServicePort, SliceTreeServicePort,
};
use ryo_language::walk::concepts::flat_preorder::types::{
    PreorderNodeCount, PreorderNodeEntry, PreorderNodeIndex, PreorderSubtreeEnd,
};
use ryo_language::walk::concepts::lexical_scope;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, BuiltinStatus, DeclOutcome, DeclPlacement, DeclSpec, LexicalSymbolLookup,
    NamespaceId, RefSpec, ScopeId, SemanticAnchorQuery, SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, FlowRegion, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, TokenSignificance, WalkDecision,
};
use ryo_language::walk::concepts::token_collector;
use ryo_language::walk::concepts::token_collector::interface::TokenCollectorServicePort;
use ryo_language::{
    ByteSpan, Count, FieldCode, Flag, Instruments, KindBits, LanguageName, NameText, Offset,
    Position, PropertyId, SyntaxProperty,
};
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError, Suite,
};
use std::io::{self, Error as IoError, Result as IoResult};
use std::path::Path;
use suites::connection::ConnectionReplay;

mod suites;

fn main() -> IoResult<()> {
    replay().map_err(IoError::other)
}

/// Run registered language interface replay cases.
fn replay() -> Result<(), ReplayError> {
    let mut suite = Suite::from_env(io::stdout())?;
    let case_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/linked/lexical_scope/case.toml");
    replay_connection(&mut suite, &case_path)?;
    replay_flat_preorder(&mut suite, &case_path)?;
    replay_lexical_scope(&mut suite, &case_path)?;
    replay_token_collector(&mut suite, &case_path)?;
    replay_decoded(&mut suite, &case_path)?;
    replay_kind_index(&mut suite, &case_path)?;
    replay_vocabulary(&mut suite, &case_path)?;
    suite.finish()
}

/// Exercise the top-level connection source-validation service replay.
fn replay_connection(suite: &mut Suite, case_path: &Path) -> Result<(), ReplayError> {
    suite.run_with::<ConnectionReplay, _>(case_path, |kit| {
        ryo_language::factory::new(
            kit.at_point("ryo_language::connection::service::ConnectionService.validate_source"),
        )
    })
}

/// Exercise the shared flat preorder traversal service replay.
fn replay_flat_preorder(suite: &mut Suite, case_path: &Path) -> Result<(), ReplayError> {
    suite.run_with::<FlatPreorderReplay, _>(case_path, |kit| {
        kit.at_point(
            "ryo_language::walk::concepts::flat_preorder::service::FlatPreorderService.walk",
        )
    })
}

/// Exercise the shared arena-indexed lexical scope service replay.
fn replay_lexical_scope(suite: &mut Suite, case_path: &Path) -> Result<(), ReplayError> {
    let span = ByteSpan {
        start: Offset::from(0_u32),
        end: Offset::from(100_u32),
    };
    suite.run_with::<LexicalScopeReplay, _>(case_path, |kit| {
        lexical_scope::factory::new(
            kit.at_point(
                "ryo_language::walk::concepts::lexical_scope::service::LexicalScopeService.query",
            ),
            span,
        )
    })
}

/// Exercise the shared preorder token collector service replay.
fn replay_token_collector(suite: &mut Suite, case_path: &Path) -> Result<(), ReplayError> {
    suite.run_with::<TokenCollectorReplay, _>(case_path, |kit| {
        kit.at_point(
            "ryo_language::walk::concepts::token_collector::service::TokenCollectorService.collect_span_tokens",
        )
    })
}

/// Exercise the shared decoded-value and binary64 formatting service replay.
fn replay_decoded(suite: &mut Suite, case_path: &Path) -> Result<(), ReplayError> {
    suite.run_with::<DecodedReplay, _>(case_path, |kit| {
        decoded::factory::new(kit.at_point(
            "ryo_language::author::concepts::decoded::service::Binary64Writer.binary64_text",
        ))
    })
}

/// Exercise the shared grammar kind-index collector service replay.
fn replay_kind_index(suite: &mut Suite, case_path: &Path) -> Result<(), ReplayError> {
    suite.run_with::<KindIndexReplay, _>(case_path, |kit| {
        kind_index::factory::new(kit.at_point(
            "ryo_language::author::concepts::kind_index::service::KindIndexService.collect_names",
        ))
    })
}

/// Exercise the shared vocabulary projection service replay.
fn replay_vocabulary(suite: &mut Suite, case_path: &Path) -> Result<(), ReplayError> {
    suite.run_with::<VocabularyReplay, _>(case_path, |kit| {
        vocabulary::factory::new(kit.at_point(
            "ryo_language::connection::concepts::vocabulary::service::VocabularyExport.project",
        ))
    })
}

/// Replay `LexicalScopeServicePort` build + O(1) query + semantic edge resolution.
struct LexicalScopeReplay;

/// Prepared input for one `LexicalScopeReplay` iteration.
struct LexicalScopePrepared<S> {
    /// Lexical scope service bound to the replay's measuring kit.
    service: S,
    /// Identifier name loaded from the fixture input.
    name: Box<str>,
}

/// Expected count of scopes observed by the replay oracle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CountAnswer(usize);

/// Construct a byte span from raw start and end offsets.
fn span(start: u32, end: u32) -> ByteSpan {
    ByteSpan {
        start: Offset::from(start),
        end: Offset::from(end),
    }
}

impl<S: LexicalScopeServicePort + 'static> ReplayCase<RecordingKit, S> for LexicalScopeReplay {
    const OPERATION: OperationId = OperationId::new("language.walk.lexical_scope");
    type Prepared = LexicalScopePrepared<S>;
    type Expected = CountAnswer;
    type Output<'a> = Result<CountAnswer, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: S,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let expected_calls =
            capture.operation_count(<Self as ReplayCase<RecordingKit, S>>::OPERATION)?;
        if expected_calls != 1_u64 {
            return Err(ReplayError::new(format!(
                "operation expected {expected_calls} calls, capture decoded 1"
            )));
        }
        let name = str::from_utf8(capture.file("input.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim();
        let expected = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim()
            .parse::<usize>()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: LexicalScopePrepared {
                service: kit,
                name: Box::from(name),
            },
            expected: CountAnswer(expected),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let ns = NamespaceId(0);
        let name = NameText::from(state.name.as_ref());
        let DeclOutcome::Primary(outer) = state.service.declare(DeclSpec {
            namespace: ns,
            name,
            kind: NameText::from("variable"),
            decl_span: span(4, 9),
            node_span: span(0, 14),
            placement: DeclPlacement::CurrentScope,
        }) else {
            return Err(ReplayError::new("expected outer primary declaration"));
        };
        let child = state.service.push_scope(span(15, 80));
        if state.service.current_scope() != child {
            return Err(ReplayError::new("active scope mismatch"));
        }
        state.service.record_node_scope(span(30, 35));
        let DeclOutcome::Primary(inner) = state.service.declare(DeclSpec {
            namespace: ns,
            name,
            kind: NameText::from("parameter"),
            decl_span: span(20, 25),
            node_span: span(20, 25),
            placement: DeclPlacement::CurrentScope,
        }) else {
            return Err(ReplayError::new("expected inner primary declaration"));
        };
        let resolved = state.service.record_ref(RefSpec {
            namespace: ns,
            name,
            span: span(40, 45),
            access: BindingAccess::Read,
            builtin: BuiltinStatus::User,
        });
        let root = state.service.pop_scope();
        state.service.set_scope(root);
        let depth = state
            .service
            .query(span(40, 45), SyntaxProperty::BindingDepth);
        let anchor = state.service.semantic_anchor(SemanticAnchorQuery {
            span: span(40, 45),
            edge: SemanticEdge::Shadowed,
        });
        let outer_view = state.service.symbol(outer);
        let inner_view = state.service.symbol(inner);
        let syms = state.service.symbol_count();
        let scopes = state.service.scope_count();
        if depth != SyntaxValue::Number(1_i64.into())
            || anchor != AnchorSpan::Found(span(0, 14))
            || !matches!(outer_view, LexicalSymbolLookup::Found(_))
            || !matches!(inner_view, LexicalSymbolLookup::Found(_))
            || !matches!(resolved, SymbolResolution::Symbol(_))
            || syms.0 != 2
            || root != ScopeId(0)
        {
            return Err(ReplayError::new("lexical scope oracle mismatch"));
        }
        Ok(CountAnswer(scopes.0))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check("scope-count", verify_count(expected, actual));
    }
}

/// Replay `DecodedServicePort` across `binary64_text`, `decoded_at`, `exact_digits`, and `property_at`.
struct DecodedReplay;

/// Prepared input for one `DecodedReplay` iteration.
struct DecodedPrepared<S> {
    /// Decoded service bound to the replay's measuring kit.
    service: S,
    /// Element table holding one decoded property entry.
    elements: Elements,
    /// Scratch buffer for binary64 formatting.
    buffer: FloatBuffer,
}

impl<S: DecodedServicePort + 'static> ReplayCase<RecordingKit, S> for DecodedReplay {
    const OPERATION: OperationId = OperationId::new("language.author.decoded");
    type Prepared = DecodedPrepared<S>;
    type Expected = CountAnswer;
    type Output<'a> = Result<CountAnswer, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: S,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let _calls = capture.operation_count(<Self as ReplayCase<RecordingKit, S>>::OPERATION)?;
        let expected = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim()
            .parse::<usize>()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let elements = Elements::empty();
        Ok(Preparation {
            prepared: DecodedPrepared {
                service: kit,
                elements,
                buffer: FloatBuffer::empty(),
            },
            expected: CountAnswer(expected),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let bits = FloatBits::from(1.5_f64.to_bits());
        let spelled = state.service.binary64_text(bits, &mut state.buffer);
        let exact = state.service.exact_digits(spelled, bits);
        let primary = state
            .service
            .decoded_at(&state.elements, Position::from(0_u32));
        let prop = state.service.property_at(
            &state.elements,
            Position::from(0_u32),
            PropertyId::from(0_u16),
        );
        if <&str>::from(spelled) != "1.5"
            || exact != Flag::Raised
            || primary != Text::Unrecorded
            || primary != prop
        {
            return Err(ReplayError::new("decoded oracle mismatch"));
        }
        Ok(CountAnswer(2_usize))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check("decoded-ok", verify_count(expected, actual));
    }
}

/// Replay `KindIndexServicePort::collect_names`.
struct KindIndexReplay;

impl<S: KindIndexServicePort + 'static> ReplayCase<RecordingKit, S> for KindIndexReplay {
    const OPERATION: OperationId = OperationId::new("language.author.kind_index");
    type Prepared = S;
    type Expected = CountAnswer;
    type Output<'a> = Result<CountAnswer, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: S,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let _calls = capture.operation_count(<Self as ReplayCase<RecordingKit, S>>::OPERATION)?;
        let expected = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim()
            .parse::<usize>()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: kit,
            expected: CountAnswer(expected),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let kinds =
            state.collect_names([NameText::from("root"), NameText::from("ident")].into_iter());
        Ok(CountAnswer(kinds.0.len()))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check("kind-count", verify_count(expected, actual));
    }
}

/// Replay `VocabularyServicePort::project`.
struct VocabularyReplay;

impl<S: VocabularyServicePort + 'static> ReplayCase<RecordingKit, S> for VocabularyReplay {
    const OPERATION: OperationId = OperationId::new("language.connection.vocabulary");
    type Prepared = S;
    type Expected = CountAnswer;
    type Output<'a> = Result<CountAnswer, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: S,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let _calls = capture.operation_count(<Self as ReplayCase<RecordingKit, S>>::OPERATION)?;
        let expected = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim()
            .parse::<usize>()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: kit,
            expected: CountAnswer(expected),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let lang = LanguageName::from("sample".to_owned());
        let projected = state.project(
            &lang,
            WalkVocabulary {
                grammar: Vec::new(),
                roots: vec![NameText::from("root")],
                node_kinds: Count::from(2_usize),
                kinds: WalkKinds(vec![NameText::from("root"), NameText::from("ident")]),
                fields: FieldNames(vec![NameText::from("")]),
                fixed: FixedNames(Vec::new()),
            },
        );
        Ok(CountAnswer(projected.kinds.len()))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check("projected-count", verify_count(expected, actual));
    }
}

/// Compare observed and expected replay counts.
fn verify_count(
    expected: &CountAnswer,
    actual: Result<CountAnswer, ReplayError>,
) -> Result<(), ReplayError> {
    actual.and_then(|got| {
        if &got == expected {
            Ok(())
        } else {
            Err(ReplayError::new(format!(
                "expected {}, got {}",
                expected.0, got.0
            )))
        }
    })
}

macro_rules! count_counterexample {
    ($($replay:ty),+ $(,)?) => {
        $(
            impl Counterexample<$replay> for CountAnswer {
                fn change(&mut self) -> Result<(), ReplayError> {
                    self.0 = self.0.wrapping_add(1_usize);
                    Ok(())
                }
            }
        )+
    };
}

count_counterexample!(
    LexicalScopeReplay,
    DecodedReplay,
    KindIndexReplay,
    VocabularyReplay,
    TokenCollectorReplay,
    FlatPreorderReplay,
);

/// Opaque node handle for [`ReplayTree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ReplayNode(usize);

/// Minimal two-node tree backing `TokenCollectorReplay`.
struct ReplayTree {
    /// Two static tokens attached to root and child nodes.
    tokens: [SyntaxToken; 2],
}

/// No-op preorder walker for [`ReplayTree`].
struct ReplayPreorder;

impl<'a, V> From<(&'a ReplayTree, &'a mut V)> for ReplayPreorder {
    fn from(_: (&'a ReplayTree, &'a mut V)) -> Self {
        Self
    }
}

impl PreorderWalkServicePort for ReplayPreorder {
    fn run(self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl SyntaxTreeServicePort for ReplayTree {
    type Node = ReplayNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = ReplayPreorder
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        ReplayNode(0_usize)
    }
    fn node(&self, node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits(if node.0 == 0_usize { 1_u16 } else { 2_u16 }),
            field: FieldCode::NO_FIELD,
            tag: OperatorTag::Absent,
            span: self.tokens[node.0].span,
        }
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }
    fn fact_bytes(
        &self,
        _: Self::Node,
        _: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        if node.0 == 0_usize {
            Flag::Lowered
        } else {
            Flag::Raised
        }
    }
    fn sibling_edges(&self, _: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn operator(&self, _: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        if node.0 == 0_usize {
            out.0.push(ReplayNode(1_usize));
        }
    }
    fn field_children(&self, _: Self::Node, _: FieldCode, _: &mut NodeList<Self::Node>) {}
    fn field_child(&self, _: Self::Node, _: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }
    fn tokens(&self, node: Self::Node, _: TokenSelection, out: &mut SyntaxTokenList) {
        out.0.push(self.tokens[node.0]);
    }
    fn span_tokens(&self, _: Self::Node, _: ByteSpan, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn file_tokens(&self, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn fact(&self, _: Self::Node, _: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn token_fact(
        &self,
        _: Self::Node,
        _: SyntaxToken,
        _: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn semantic_diagnostics(&self, _: &mut DiagnosticSpanList) {}
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }
    fn has_token_kind(&self, _: KindBits) -> Flag {
        Flag::Raised
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn scoped_directives(&self, _: &mut ScopedDirectiveList) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _: BindingNodeFilter, _: &mut NodeList<Self::Node>) {}
    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn semantic_edge_with_ancestors(
        &self,
        _: Self::Node,
        _: SemanticEdge,
        _: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn has_semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> Flag {
        Flag::Lowered
    }
}

/// Replay `TokenCollectorServicePort::collect_file_tokens`.
struct TokenCollectorReplay;

/// Prepared state for one `TokenCollectorReplay` iteration.
struct TokenCollectorPrepared<I> {
    /// Measuring kit bound to the collector service.
    instruments: I,
    /// Two-node sample tree whose tokens are collected.
    tree: ReplayTree,
}

/// Decode a single-call count answer from a replay capture.
fn decode_single_count(capture: &Capture, op: OperationId) -> Result<CountAnswer, ReplayError> {
    let expected_calls = capture.operation_count(op)?;
    if expected_calls != 1_u64 {
        return Err(ReplayError::new(format!(
            "operation expected {expected_calls} calls, capture decoded 1"
        )));
    }
    let expected = str::from_utf8(capture.file("answer.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .trim()
        .parse::<usize>()
        .map_err(|error| ReplayError::new(error.to_string()))?;
    Ok(CountAnswer(expected))
}

impl<I: Instruments + 'static> ReplayCase<RecordingKit, I> for TokenCollectorReplay {
    const OPERATION: OperationId = OperationId::new("language.walk.token_collector");
    type Prepared = TokenCollectorPrepared<I>;
    type Expected = CountAnswer;
    type Output<'a> = Result<CountAnswer, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let expected =
            decode_single_count(capture, <Self as ReplayCase<RecordingKit, I>>::OPERATION)?;
        Ok(Preparation {
            prepared: TokenCollectorPrepared {
                instruments: kit,
                tree: ReplayTree {
                    tokens: [
                        SyntaxToken {
                            kind: KindBits(10_u16),
                            field: FieldCode::NO_FIELD,
                            span: span(0, 4),
                            significance: TokenSignificance::Trivia,
                        },
                        SyntaxToken {
                            kind: KindBits(11_u16),
                            field: FieldCode::NO_FIELD,
                            span: span(4, 8),
                            significance: TokenSignificance::Significant,
                        },
                    ],
                },
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let collector = token_collector::factory::new(state.instruments.clone(), &state.tree);
        let mut tokens = SyntaxTokenList(Vec::new());
        collector.collect_file_tokens(TokenSelection::All, &mut tokens);
        Ok(CountAnswer(tokens.0.len()))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check("token-count", verify_count(expected, actual));
    }
}

/// Compact two-node slice tree replayed through `FlatPreorderServicePort`.
struct ReplaySliceTree([PreorderNodeEntry; 2]);

impl SliceTreeServicePort for ReplaySliceTree {
    type Node = usize;
    fn node_count(&self) -> PreorderNodeCount {
        PreorderNodeCount(self.0.len())
    }
    fn flat_entry(&self, index: PreorderNodeIndex) -> PreorderNodeEntry {
        self.0[index.0]
    }
    fn make_node(&self, index: PreorderNodeIndex) -> Result<Self::Node, WalkError> {
        Ok(index.0)
    }
    fn flat_node_facts(&self, node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: self.0[node].kind,
            field: FieldCode::NO_FIELD,
            tag: OperatorTag::Absent,
            span: span(0, 4),
        }
    }
}

/// Counting preorder visitor for `FlatPreorderReplay`.
struct ReplayCountVisitor(usize);

impl PreorderVisitorServicePort<usize> for ReplayCountVisitor {
    fn interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }
    fn structural_interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }
    fn enter(&mut self, _node: usize, _facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.0 = self.0.saturating_add(1_usize);
        Ok(WalkDecision::Descend)
    }
    fn enter_ancestor(&mut self, _node: usize, _kind: KindBits) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }
    fn leave(&mut self, _node: usize) {}
    fn visit_leaf(&mut self, _node: usize, _facts: NodeFacts) -> Result<(), WalkError> {
        self.0 = self.0.saturating_add(1_usize);
        Ok(())
    }
}

/// Replay `FlatPreorderServicePort::walk`.
struct FlatPreorderReplay;

/// Prepared state for one `FlatPreorderReplay` iteration.
struct FlatPreorderPrepared<I> {
    /// Measuring kit bound to the flat preorder service.
    instruments: I,
    /// Two-node sample flat tree.
    tree: ReplaySliceTree,
}

impl<I: Instruments + 'static> ReplayCase<RecordingKit, I> for FlatPreorderReplay {
    const OPERATION: OperationId = OperationId::new("language.walk.flat_preorder");
    type Prepared = FlatPreorderPrepared<I>;
    type Expected = CountAnswer;
    type Output<'a> = Result<CountAnswer, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let expected =
            decode_single_count(capture, <Self as ReplayCase<RecordingKit, I>>::OPERATION)?;
        Ok(Preparation {
            prepared: FlatPreorderPrepared {
                instruments: kit,
                tree: ReplaySliceTree([
                    PreorderNodeEntry {
                        kind: KindBits(0_u16),
                        is_leaf: Flag::Lowered,
                        subtree_end: PreorderSubtreeEnd(2_usize),
                    },
                    PreorderNodeEntry {
                        kind: KindBits(1_u16),
                        is_leaf: Flag::Raised,
                        subtree_end: PreorderSubtreeEnd(2_usize),
                    },
                ]),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let mut visitor = ReplayCountVisitor(0_usize);
        flat_preorder::factory::new(state.instruments.clone(), &state.tree, &mut visitor)
            .walk()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(CountAnswer(visitor.0))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check("walk-count", verify_count(expected, actual));
    }
}
