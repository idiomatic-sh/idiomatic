//! Unit proofs for `MatcherLexicalSessionService`: fail-loud AST-op rejection, sequential
//! `StreamFirst` + `DescendantAxis`, multi-snapshot `CollectLast`, `MatchFlow::Stop` propagation,
//! and AST scratch preservation across rejected files.

use super::super as parent_test;
use super::super::super::factory;
use super::super::super::interface::{MatcherLexicalSessionServicePort as _, MatcherServicePort};
use super::super::super::service::{MatcherLexicalSessionService, MatcherSessionService};
use super::super::super::types::{NodeStep, VmMatchTarget};
use super::super::EmptyTree;
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, AxisExec, ClauseId, CompiledFactConst, CompiledFactTest, CompiledFieldIndexTest,
    DescAncDepth, DynNeedleTarget, EdgeId, FieldScope, InlineKinds, KeyOrderGuard, KindFilter,
    LexicalNoNode, NeedleSlot, OpSpellingFilter, SibKeyMode, SibPosFilter, SourceBytes, TokScope,
};
use crate::direct_match::concepts::vm_ops::schema::{
    ChildAxisData, CompiledChildThrough, DescAxisData, DescLowerBound, DescUpperBound,
    NodeAxisData, OpCheckData, SemanticEdgeData, SibAxisData, SiblingRange, VmOp,
};
use crate::direct_match::schema::CompiledClause;
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeFacts, OperatorTag, SemanticEdge, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, Integer, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralMatch,
    StructuralTest,
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask, WordText,
};
use std::sync::atomic::{AtomicUsize, Ordering};

struct FakeLexicalFile {
    tokens: Vec<SyntaxToken>,
    fact_calls: AtomicUsize,
}

impl FakeLexicalFile {
    fn new(tokens: Vec<SyntaxToken>) -> Self {
        Self {
            tokens,
            fact_calls: AtomicUsize::new(0),
        }
    }
}

impl LexicalFileServicePort for FakeLexicalFile {
    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        for &tok in &self.tokens {
            let keep = match selection {
                TokenSelection::All => true,
                TokenSelection::SignificantOnly => {
                    tok.significance == TokenSignificance::Significant
                }
                TokenSelection::Only(mask) => mask[tok.kind] == Flag::Raised,
            };
            if keep {
                out.0.push(tok);
            }
        }
    }

    fn token_fact(
        &self,
        _tok: SyntaxToken,
        _prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        let prev = self.fact_calls.fetch_add(1, Ordering::Relaxed);
        assert!(prev < usize::MAX);
        Ok(SyntaxValue::Number(Integer::from(1_i64)))
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }

    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Raised
    }

    fn comments(&self) -> &[RawComment] {
        &[]
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
}

fn clause_with_ops(ops: Vec<VmOp>) -> CompiledClause {
    let mut clause = parent_test::trivial_emit_clause();
    clause.vm.ops = ops.into_boxed_slice();
    clause
}

fn desc_tok_op(src: u8, dst: u8, sub_len: u16, kind: KindBits, exec: AxisExec) -> VmOp {
    let mut mask = KindMask::EMPTY;
    mask.extend([kind]);
    VmOp::DescendantAxis(Box::new(DescAxisData {
        src,
        dst,
        sub_len,
        edge_id: EdgeId(0),
        element: MatchElement::Token,
        kinds: KindFilter::One(kind),
        tok_scope: TokScope::Filtered(Box::new(mask)),
        stops: Box::new([]),
        skip_mask: Box::new(KindMask::EMPTY),
        key_mode: SibKeyMode::Unkeyed,
        needles_idx: NeedleSlot::Absent,
        dyn_needle: DynNeedleTarget::Absent,
        min_bound: DescLowerBound::Unbounded,
        max_bound: DescUpperBound::Unbounded,
        flat_tokens: Flag::Raised,
        exec,
        anc: AncScope::None,
        anc_depth: DescAncDepth::None,
    }))
}

fn tok(kind: u16, start: u32, end: u32) -> SyntaxToken {
    SyntaxToken {
        kind: KindBits(kind),
        field: FieldCode(0),
        span: ByteSpan {
            start: Offset(start),
            end: Offset(end),
        },
        significance: TokenSignificance::Significant,
    }
}

fn run_clause(
    lexical: &FakeLexicalFile,
    source: &[u8],
    clause: &CompiledClause,
) -> Result<MatchedHits<LexicalNoNode>, WalkError> {
    let service = factory::new(Off);
    let mut scratch = service.new_scratch();
    let mut session = MatcherLexicalSessionService::from((&service, &mut scratch, lexical));
    let mut line_starts = Vec::new();
    let mut extra_anc = Vec::new();
    let mut hits = MatchedHits {
        headers: Vec::new(),
        bindings: Vec::new(),
        anc_counts: Vec::new(),
    };
    let mut step = NodeStep {
        source: SourceBytes(source),
        line_starts: &mut line_starts,
        base_ancestors: &[],
        base_anc_counts: &[],
        extra_ancestors: &mut extra_anc,
        line_tokens: &[],
    };
    let facts = NodeFacts {
        kind: KindBits(0),
        field: FieldCode(0),
        span: ByteSpan {
            start: Offset(0),
            end: Offset(u32::try_from(source.len()).expect("len fits u32")),
        },
        tag: OperatorTag::Absent,
    };
    session.match_lexical_root(
        &mut VmMatchTarget {
            step: &mut step,
            hits: &mut hits,
        },
        ClauseId(0),
        facts,
        clause,
    )?;
    Ok(hits)
}

const fn test_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    }
}

#[test]
fn lexical_vm_rejects_every_ast_only_vm_op_with_library_error() {
    let lexical = FakeLexicalFile::new(Vec::new());
    let any_inline = InlineKinds {
        k0: u16::MAX,
        k1: u16::MAX,
    };
    let node_axis = || {
        Box::new(NodeAxisData {
            src: 0,
            dst: 1,
            sub_len: 2,
            memo_id: EdgeId(0),
            field: FieldCode(0),
            kinds: KindFilter::Any,
            stops: Box::new([]),
            exec: AxisExec::ProbeExists,
            anc: AncScope::None,
        })
    };
    let ast_only_ops = vec![
        VmOp::CheckFieldIndex {
            reg: 0,
            test: CompiledFieldIndexTest {
                operator: Comparison::Equal,
                expected: Count(0),
            },
        },
        VmOp::CheckTag {
            reg: 0,
            tags: Box::new([]),
        },
        VmOp::CheckOp {
            reg: 0,
            data: Box::new(OpCheckData {
                allow: OpSpellingFilter::Any,
                exclude: Box::new([]),
            }),
        },
        VmOp::FieldNode {
            src: 0,
            dst: 1,
            field: FieldCode(0),
            kinds: any_inline,
            sub_len: 2,
            exec: AxisExec::ProbeExists,
            anc: AncScope::None,
        },
        VmOp::ParentNode {
            src: 0,
            dst: 1,
            kinds: any_inline,
            sub_len: 2,
            exec: AxisExec::ProbeExists,
            anc: AncScope::None,
        },
        VmOp::FieldNodeMulti(node_axis()),
        VmOp::ParentNodeMulti(node_axis()),
        VmOp::NearestNode(node_axis()),
        VmOp::AncestorNode(node_axis()),
        VmOp::SemanticEdge(Box::new(SemanticEdgeData {
            src: 0,
            dst: 1,
            sub_len: 2,
            memo_id: EdgeId(0),
            edge: SemanticEdge::Declaration,
            kinds: KindFilter::Any,
            exec: AxisExec::ProbeExists,
            anc: AncScope::None,
        })),
        VmOp::ChildAxis(Box::new(ChildAxisData {
            src: 0,
            dst: 1,
            sub_len: 2,
            field: FieldScope::Any,
            element: MatchElement::Node,
            kinds: KindFilter::Any,
            tok_scope: TokScope::All,
            through: CompiledChildThrough::Direct,
            pos_filter: SibPosFilter::Any,
            exec: AxisExec::ProbeExists,
            anc: AncScope::None,
        })),
        VmOp::SiblingAxis(Box::new(SibAxisData {
            src: 0,
            dst: 1,
            sub_len: 2,
            edge_id: EdgeId(0),
            nav: Navigation::Next,
            element: MatchElement::Node,
            kinds: KindFilter::Any,
            key_mode: SibKeyMode::Unkeyed,
            range: SiblingRange::All,
            order_guard: KeyOrderGuard::Any,
            exec: AxisExec::ProbeExists,
            anc: AncScope::None,
        })),
        // AST-node DescendantAxis must also fail loudly.
        VmOp::DescendantAxis(Box::new(DescAxisData {
            src: 0,
            dst: 1,
            sub_len: 2,
            edge_id: EdgeId(0),
            element: MatchElement::Node,
            kinds: KindFilter::Any,
            tok_scope: TokScope::All,
            stops: Box::new([]),
            skip_mask: Box::new(KindMask::EMPTY),
            key_mode: SibKeyMode::Unkeyed,
            needles_idx: NeedleSlot::Absent,
            dyn_needle: DynNeedleTarget::Absent,
            min_bound: DescLowerBound::Unbounded,
            max_bound: DescUpperBound::Unbounded,
            flat_tokens: Flag::Lowered,
            exec: AxisExec::ProbeExists,
            anc: AncScope::None,
            anc_depth: DescAncDepth::None,
        })),
        // Stop-bearing token DescendantAxis must also fail loudly.
        VmOp::DescendantAxis(Box::new(DescAxisData {
            src: 0,
            dst: 1,
            sub_len: 2,
            edge_id: EdgeId(0),
            element: MatchElement::Token,
            kinds: KindFilter::Any,
            tok_scope: TokScope::All,
            stops: Box::new([KindBits(5)]),
            skip_mask: Box::new(KindMask::EMPTY),
            key_mode: SibKeyMode::Unkeyed,
            needles_idx: NeedleSlot::Absent,
            dyn_needle: DynNeedleTarget::Absent,
            min_bound: DescLowerBound::Unbounded,
            max_bound: DescUpperBound::Unbounded,
            flat_tokens: Flag::Lowered,
            exec: AxisExec::ProbeExists,
            anc: AncScope::None,
            anc_depth: DescAncDepth::None,
        })),
    ];

    for op in ast_only_ops {
        let clause = clause_with_ops(vec![op, VmOp::EndSub, VmOp::Emit]);
        let res = run_clause(&lexical, b"abc", &clause);
        assert!(
            matches!(res, Err(WalkError::Library)),
            "AST-only op must fail loudly with WalkError::Library, got {res:?}"
        );
    }
}

#[test]
fn lexical_stream_first_followed_by_probe_exists_restores_cont_and_stops_on_first() {
    // `ProbeExists` at pc=3 overwrites `conts[0]` with `EndFrame::Probe { hit: Raised }` and
    // `cont_end_pc[0]` with `4`. Without restoring `conts[0] = EndFrame::Stream { cand_hit: Raised }`
    // and `cont_end_pc[0] = 2`, `StreamFirst` fails to see `cand_hit: Raised` and keeps scanning `a2`!
    let src = b"a1 a2 b1";
    let lexical = FakeLexicalFile::new(vec![tok(1, 0, 2), tok(1, 3, 5), tok(2, 6, 8)]);
    let clause = clause_with_ops(vec![
        desc_tok_op(0, 1, 3, KindBits(1), AxisExec::StreamFirst),
        VmOp::CaptureWhole {
            reg: 1,
            slot: Count(0),
        },
        VmOp::EndSub,
        desc_tok_op(0, 2, 2, KindBits(2), AxisExec::ProbeExists),
        VmOp::EndSub,
        VmOp::Emit,
    ]);
    let hits = run_clause(&lexical, src, &clause).expect("StreamFirst + ProbeExists succeeds");
    assert_eq!(
        hits.headers.len(),
        1,
        "StreamFirst must stop after `a1` using restored `conts[0]`"
    );
    assert_eq!(hits.bindings[0].start, Offset(0));
    assert_eq!(hits.bindings[0].end, Offset(2));
}

#[test]
fn lexical_nested_stream_exists_followed_by_probe_exists_restores_end_pc() {
    // Outer `CollectLast` (kind 1: `r1`, `r2`, depth 0, end_pc = 7) wraps sequential
    // `StreamExists` (kind 2: `a1`, `a2`, depth 1, end_pc = 4) + `ProbeExists` (kind 3: `b1`,
    // depth 1, end_pc = 6). `ProbeExists` overwrites `cont_end_pc[1]` with `6`; without restoring
    // `cont_end_pc[1] = 4`, candidate `a2` falls through `EndSub` at pc=4 AND pc=7 to `Emit`
    // directly on `r1`, producing forbidden `(r1, a2)`!
    //   0: DescendantAxis(CollectLast, kind 1 -> reg 1, sub_len = 8)  [end_pc=7, cont_pc=8]
    //   1:   CaptureWhole(reg 1 -> slot 0)
    //   2:   DescendantAxis(StreamExists, kind 2 -> reg 2, sub_len = 3)  [end_pc=4, cont_pc=5]
    //   3:     CaptureWhole(reg 2 -> slot 1)
    //   4:     EndSub
    //   5:   DescendantAxis(ProbeExists, kind 3 -> reg 3, sub_len = 2)  [end_pc=6, cont_pc=7]
    //   6:     EndSub
    //   7:   EndSub  (closes outer CollectLast)
    //   8: Emit
    let src = b"r1 r2 a1 a2 b1";
    let lexical = FakeLexicalFile::new(vec![
        tok(1, 0, 2),
        tok(1, 3, 5),
        tok(2, 6, 8),
        tok(2, 9, 11),
        tok(3, 12, 14),
    ]);
    let clause = clause_with_ops(vec![
        desc_tok_op(0, 1, 8, KindBits(1), AxisExec::CollectLast),
        VmOp::CaptureWhole {
            reg: 1,
            slot: Count(0),
        },
        desc_tok_op(0, 2, 3, KindBits(2), AxisExec::StreamExists),
        VmOp::CaptureWhole {
            reg: 2,
            slot: Count(1),
        },
        VmOp::EndSub,
        desc_tok_op(0, 3, 2, KindBits(3), AxisExec::ProbeExists),
        VmOp::EndSub,
        VmOp::EndSub,
        VmOp::Emit,
    ]);
    let hits = run_clause(&lexical, src, &clause)
        .expect("CollectLast wrapping sequential StreamExists + ProbeExists succeeds");
    let mut pairs = Vec::new();
    for header in &hits.headers {
        let start = usize::try_from(header.bindings_start.0).expect("start fits");
        assert_eq!(header.bindings_len.0, 2);
        let r = &src[usize::try_from(hits.bindings[start].start.0).expect("s")
            ..usize::try_from(hits.bindings[start].end.0).expect("e")];
        let a = &src[usize::try_from(hits.bindings[start + 1].start.0).expect("s")
            ..usize::try_from(hits.bindings[start + 1].end.0).expect("e")];
        pairs.push((r, a));
    }
    assert_eq!(
        pairs,
        vec![
            (b"r2".as_slice(), b"a1".as_slice()),
            (b"r2".as_slice(), b"a2".as_slice()),
        ],
        "only `r2`'s pairs must be emitted; `a2` must close pc=4 using restored `cont_end_pc[1]`"
    );
}

#[test]
fn lexical_collect_last_wrapping_stream_exists_preserves_outer_snapshots() {
    // Outer `CollectLast` (kind 1: `a1`, `a2`) wraps inner `StreamExists` (kind 2: `b1`, `b2`).
    // When inner `StreamExists` finishes normally, it MUST NOT truncate `snap_slots`/`snap_ends`
    // appended by outer `CollectLast`'s `EndSub`!
    //   0: DescendantAxis(CollectLast, kind 1 -> reg 1, sub_len = 6)
    //   1:   CaptureWhole(reg 1 -> slot 0)
    //   2:   DescendantAxis(StreamExists, kind 2 -> reg 2, sub_len = 3)
    //   3:     CaptureWhole(reg 2 -> slot 1)
    //   4:     EndSub  (closes StreamExists -> continues at pc = 5)
    //   5:   EndSub    (closes CollectLast -> appends [slot 0, slot 1] snapshot!)
    //   6: Emit
    let src = b"a1 a2 b1 b2";
    let lexical = FakeLexicalFile::new(vec![
        tok(1, 0, 2),
        tok(1, 3, 5),
        tok(2, 6, 8),
        tok(2, 9, 11),
    ]);
    let clause = clause_with_ops(vec![
        desc_tok_op(0, 1, 6, KindBits(1), AxisExec::CollectLast),
        VmOp::CaptureWhole {
            reg: 1,
            slot: Count(0),
        },
        desc_tok_op(0, 2, 3, KindBits(2), AxisExec::StreamExists),
        VmOp::CaptureWhole {
            reg: 2,
            slot: Count(1),
        },
        VmOp::EndSub,
        VmOp::EndSub,
        VmOp::Emit,
    ]);
    let hits =
        run_clause(&lexical, src, &clause).expect("CollectLast wrapping StreamExists succeeds");
    let mut pairs = Vec::new();
    for header in &hits.headers {
        let start = usize::try_from(header.bindings_start.0).expect("start fits");
        assert_eq!(header.bindings_len.0, 2);
        let a = &src[usize::try_from(hits.bindings[start].start.0).expect("s")
            ..usize::try_from(hits.bindings[start].end.0).expect("e")];
        let b = &src[usize::try_from(hits.bindings[start + 1].start.0).expect("s")
            ..usize::try_from(hits.bindings[start + 1].end.0).expect("e")];
        pairs.push((a, b));
    }
    assert_eq!(
        pairs,
        vec![
            (b"a2".as_slice(), b"b1".as_slice()),
            (b"a2".as_slice(), b"b2".as_slice()),
        ],
        "outer CollectLast snapshots must survive inner StreamExists completion"
    );
}

#[test]
fn lexical_nested_collect_last_compacts_outer_replayed_snapshots() {
    // Outer `CollectLast` (kind 1: `a1`, `a2`) wraps inner `CollectLast` (kind 2: `b1`, `b2`).
    // Inner `CollectLast` replays into outer `CollectLast`'s `EndSub`, appending outer snapshots
    // after `my_ends_end`, which MUST be compacted cleanly down to `my_slots_base`/`my_ends_base`.
    let src = b"a1 a2 b1 b2";
    let lexical = FakeLexicalFile::new(vec![
        tok(1, 0, 2),
        tok(1, 3, 5),
        tok(2, 6, 8),
        tok(2, 9, 11),
    ]);
    let clause = clause_with_ops(vec![
        desc_tok_op(0, 1, 6, KindBits(1), AxisExec::CollectLast),
        VmOp::CaptureWhole {
            reg: 1,
            slot: Count(0),
        },
        desc_tok_op(0, 2, 3, KindBits(2), AxisExec::CollectLast),
        VmOp::CaptureWhole {
            reg: 2,
            slot: Count(1),
        },
        VmOp::EndSub,
        VmOp::EndSub,
        VmOp::Emit,
    ]);
    let hits = run_clause(&lexical, src, &clause).expect("nested CollectLast succeeds");
    assert_eq!(
        hits.headers.len(),
        1,
        "nested CollectLast must compact outer replayed snapshots and emit `(a2, b2)`"
    );
    let start = usize::try_from(hits.headers[0].bindings_start.0).expect("start fits");
    assert_eq!(hits.headers[0].bindings_len.0, 2);
    let a = &src[usize::try_from(hits.bindings[start].start.0).expect("s")
        ..usize::try_from(hits.bindings[start].end.0).expect("e")];
    let b = &src[usize::try_from(hits.bindings[start + 1].start.0).expect("s")
        ..usize::try_from(hits.bindings[start + 1].end.0).expect("e")];
    assert_eq!((a, b), (b"a2".as_slice(), b"b2".as_slice()));
}

#[test]
fn lexical_collect_last_preserves_multi_snapshot_boundaries() {
    // Compile a real `File -> Descendant(Seal::Last, Token(1), Capture("([xy]\\d)"))` plan so
    // `CollectLast` produces 2 snapshots per token (`x1`,`x2` then `y1`,`y2`).
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::File,
                kinds: Vec::new(),
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Descendant,
                    through: EdgePath::Direct,
                    seal: Seal::Last,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Token,
                        kinds: vec![KindBits(1)],
                        tests: vec![StructuralTest::Capture(WordText::from(
                            r"([xy]\d)".to_owned(),
                        ))],
                        edges: Vec::new(),
                        capture: CaptureMode::Project,
                    },
                }],
                capture: CaptureMode::Local,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let comp = compiler::factory::new(Off);
    let program = comp
        .compile_with_capabilities(&[], test_caps(), &[plan])
        .expect("compile multi-snapshot CollectLast plan");
    let clause = &program.body.clauses[0];

    let src = b"x1 x2|y1 y2";
    let lexical = FakeLexicalFile::new(vec![tok(1, 0, 5), tok(1, 6, 11)]);
    let hits = run_clause(&lexical, src, clause).expect("multi-snapshot CollectLast succeeds");
    assert_eq!(
        hits.headers.len(),
        2,
        "CollectLast must preserve both inner snapshots of the last candidate"
    );
    let mut captured = Vec::new();
    for header in &hits.headers {
        let start = usize::try_from(header.bindings_start.0).expect("start fits");
        assert_eq!(header.bindings_len.0, 1);
        let grp = &src[usize::try_from(hits.bindings[start].start.0).expect("s")
            ..usize::try_from(hits.bindings[start].end.0).expect("e")];
        captured.push(grp);
    }
    assert_eq!(captured, vec![b"y1".as_slice(), b"y2".as_slice()]);
}

#[test]
fn lexical_stream_propagates_match_flow_stop_from_outer_probe() {
    let src = b"a1 b1 b2 c1 c2";
    let lexical = FakeLexicalFile::new(vec![
        tok(1, 0, 2),
        tok(2, 3, 5),
        tok(2, 6, 8),
        tok(3, 9, 11),
        tok(3, 12, 14),
    ]);
    let clause = clause_with_ops(vec![
        desc_tok_op(0, 1, 7, KindBits(1), AxisExec::ProbeExists),
        desc_tok_op(0, 2, 5, KindBits(2), AxisExec::StreamExists),
        desc_tok_op(0, 3, 3, KindBits(3), AxisExec::StreamExists),
        VmOp::CheckFact {
            reg: 3,
            test: Box::new(CompiledFactTest {
                property: SyntaxProperty::NumericRadix,
                operator: Comparison::Equal,
                expected: CompiledFactConst::Number(1),
            }),
        },
        VmOp::EndSub,
        VmOp::EndSub,
        VmOp::EndSub,
        VmOp::Emit,
    ]);
    let hits =
        run_clause(&lexical, src, &clause).expect("nested ProbeExists + StreamExists succeeds");
    assert_eq!(hits.headers.len(), 1);
    assert_eq!(
        lexical.fact_calls.load(Ordering::Relaxed),
        1,
        "MatchFlow::Stop must propagate through nested StreamExists without scanning b2 or c2"
    );
}

#[test]
fn lexical_session_preserves_warm_ast_scratch_capacities() {
    let service = factory::new(Off);
    let mut scratch = service.new_scratch();
    let tree = EmptyTree;

    // 1. Warm up AST-only scratch capacities inside `scratch`.
    scratch.0.field_counts.reserve(64);
    scratch.0.anc_pool.reserve(64);
    scratch.0.anc_probe_memo.reserve(64);
    scratch.0.sibling_buckets[0].reserve(64);
    scratch.0.desc_slot_lookup.reserve(64);

    // 2. Run a rejected-file lexical session borrowing the SAME worker `scratch`.
    {
        let lexical = FakeLexicalFile::new(vec![tok(1, 0, 2)]);
        let mut lex_session =
            MatcherLexicalSessionService::from((&service, &mut scratch, &lexical));
        lex_session.reset_lexical_program();
    }

    // 3. Open an AST session and prove ALL warm AST scratch capacities survived untouched.
    {
        let ast_session = MatcherSessionService::from((&service, &mut scratch, &tree));
        let state = ast_session.state_for_test();
        assert!(
            state.field_counts.capacity() >= 64,
            "field_counts capacity must survive a rejected-file lexical session"
        );
        assert!(
            state.anc_pool.capacity() >= 64,
            "anc_pool capacity must survive a rejected-file lexical session"
        );
        assert!(
            state.anc_probe_memo.capacity() >= 64,
            "anc_probe_memo capacity must survive a rejected-file lexical session"
        );
        assert!(
            state.sibling_index.slots[0].buckets.capacity() >= 64,
            "sibling_buckets capacity must survive a rejected-file lexical session"
        );
        assert!(
            state.desc_index.slot_lookup.capacity() >= 64,
            "desc_slot_lookup capacity must survive a rejected-file lexical session"
        );
    }
}
