//! Round 3 early-semantic accounting, capability parity, and cross-order consistency matrix for `oxc_tree`.

use super::super::factory as oxc_tree_factory;
use super::adapter_probe_test::{self, NoopLex, UnitDecoder};
use super::facts;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeList, NodeLookup, SemanticEdge};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort as _, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, MeasurementCount, NameText, OutcomeName,
    PointName, SyntaxAcceptance, SyntaxProperty,
};
use ryo_language::{MultiValuedFields, RawNameNormalization, SyntaxPropertyMask};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

type Input = fn() -> Result<&'static str, WalkError>;
type Value = &'static str;
type Failure = WalkError;

/// Recorder capturing both entered point names and reported `MeasurementCount` totals.
#[derive(Clone, Default)]
struct CountRecorder {
    points: Arc<Mutex<Vec<&'static str>>>,
    counts: Arc<Mutex<BTreeMap<&'static str, u64>>>,
}

impl CountRecorder {
    fn count(&self, name: &str) -> u64 {
        self.counts
            .lock()
            .expect("lock counts")
            .get(name)
            .copied()
            .unwrap_or(0)
    }

    fn reset(&self) {
        self.points.lock().expect("lock points").clear();
        self.counts.lock().expect("lock counts").clear();
    }
}

impl Instruments for CountRecorder {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        self.points
            .lock()
            .expect("lock points")
            .push(<&str>::from(point));
    }

    fn leave(&self, _start: Self::Start, counts: &[MeasurementCount]) {
        let mut map = self.counts.lock().expect("lock counts");
        for entry in counts {
            *map.entry(<&str>::from(entry.name)).or_insert(0) += u64::from(entry.value);
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

fn open_session<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, TreeSessionContext { consumer, storage }));
    session.open_tree(file, source)
}

/// Resolved target node and ancestor-kind chain for one semantic edge.
#[derive(Debug, PartialEq, Eq)]
struct EdgeTargetSnapshot {
    kind: KindBits,
    span: ByteSpan,
    ancestors: Vec<KindBits>,
}

/// Snapshot of binding, qualification, and semantic-edge results across every node in a file.
#[derive(Debug, PartialEq, Eq)]
struct SemanticSnapshot {
    binding_facts: Vec<(ByteSpan, SyntaxProperty, SyntaxValue)>,
    edges: Vec<(ByteSpan, SemanticEdge, Option<EdgeTargetSnapshot>)>,
}

fn snapshot_bindings<T>(tree: &T) -> Result<SemanticSnapshot, WalkError>
where
    T: SyntaxTreeServicePort,
{
    const PROPS: [SyntaxProperty; 10] = [
        SyntaxProperty::BindingId,
        SyntaxProperty::BindingKind,
        SyntaxProperty::BindingState,
        SyntaxProperty::BindingAccess,
        SyntaxProperty::BindingReads,
        SyntaxProperty::BindingWrites,
        SyntaxProperty::BindingValueReads,
        SyntaxProperty::BindingDepth,
        SyntaxProperty::BindingTarget,
        SyntaxProperty::QualifiedName,
    ];
    let mut binding_facts = Vec::new();
    let mut edges = Vec::new();
    let mut ancs = NodeList(Vec::new());
    for (node, facts) in adapter_probe_test::collect_nodes(tree) {
        for prop in PROPS {
            let val = tree.fact(node, prop)?;
            if val != SyntaxValue::Absent {
                binding_facts.push((facts.span, prop, val));
            }
        }
        for edge in [SemanticEdge::Declaration, SemanticEdge::Shadowed] {
            ancs.0.clear();
            let entry = match tree.semantic_edge_with_ancestors(node, edge, &mut ancs) {
                NodeLookup::Found(target) => {
                    let tf = tree.node(target);
                    let chain = ancs.0.iter().map(|&anc| tree.node(anc).kind).collect();
                    Some(EdgeTargetSnapshot {
                        kind: tf.kind,
                        span: tf.span,
                        ancestors: chain,
                    })
                }
                NodeLookup::Absent => None,
            };
            edges.push((facts.span, edge, entry));
        }
    }
    Ok(SemanticSnapshot {
        binding_facts,
        edges,
    })
}

fn query_flow_and_scope<T>(tree: &T) -> Result<usize, WalkError>
where
    T: SyntaxTreeServicePort,
{
    let fn_kind = syntax_types::kind_bits(Kind::Node(Node::FunctionDeclaration));
    let mut count = 0_usize;
    for (node, facts) in adapter_probe_test::collect_nodes(tree) {
        drop(tree.fact(node, SyntaxProperty::ScopeId)?);
        drop(tree.fact(node, SyntaxProperty::FlowPath)?);
        drop(tree.fact(node, SyntaxProperty::FlowReachable)?);
        drop(tree.fact(node, SyntaxProperty::FlowImplicitReturn)?);
        if facts.kind == fn_kind {
            let region = tree.flow_region(node)?;
            assert!(!region.graph.blocks.is_empty());
            count += 1;
        }
    }
    Ok(count)
}

#[derive(Clone, Copy)]
enum QueryOrder {
    BindingsThenFlowThenBindings,
    FlowThenBindings,
    SyntacticOnly,
    CheapFactsOnly,
    BindingsOnly,
    ScopeOnly,
}

struct MatrixConsumer {
    order: QueryOrder,
    before: Option<SemanticSnapshot>,
    after: Option<SemanticSnapshot>,
    flow_fns: usize,
}

impl MatrixConsumer {
    const fn new(order: QueryOrder) -> Self {
        Self {
            order,
            before: None,
            after: None,
            flow_fns: 0,
        }
    }
}

struct MatrixWalk<'a, T>(&'a mut MatrixConsumer, &'a T);

impl<'a, T> From<(&'a mut MatrixConsumer, &'a T)> for MatrixWalk<'a, T> {
    fn from((consumer, tree): (&'a mut MatrixConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for MatrixConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = MatrixWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for MatrixWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        match self.0.order {
            QueryOrder::SyntacticOnly => {
                let nodes = adapter_probe_test::collect_nodes(self.1);
                assert!(!nodes.is_empty());
            }
            QueryOrder::CheapFactsOnly => {
                let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
                for (node, facts) in adapter_probe_test::collect_nodes(self.1) {
                    drop(self.1.fact(node, SyntaxProperty::StaticName)?);
                    drop(self.1.fact(node, SyntaxProperty::NumericRadix)?);
                    drop(self.1.fact(node, SyntaxProperty::NumericValue)?);
                    drop(self.1.fact(node, SyntaxProperty::NumericExact)?);
                    drop(self.1.fact(node, SyntaxProperty::ExpressionPure)?);
                    drop(self.1.fact(node, SyntaxProperty::ExpressionKey)?);
                    drop(self.1.fact(node, SyntaxProperty::FlowReachable)?);
                    if facts.kind != ident_kind {
                        drop(self.1.fact(node, SyntaxProperty::StringDecoded)?);
                        drop(self.1.fact(node, SyntaxProperty::StringEscaped)?);
                        drop(self.1.fact(node, SyntaxProperty::PatternStatus)?);
                        drop(self.1.fact(node, SyntaxProperty::PatternFlags)?);
                    }
                    drop(self.1.fact(node, SyntaxProperty::QualifiedName)?);
                }
            }
            QueryOrder::BindingsOnly => {
                self.0.before = Some(snapshot_bindings(self.1)?);
            }
            QueryOrder::ScopeOnly => {
                for (node, _) in adapter_probe_test::collect_nodes(self.1) {
                    drop(self.1.fact(node, SyntaxProperty::ScopeId)?);
                }
            }
            QueryOrder::BindingsThenFlowThenBindings => {
                self.0.before = Some(snapshot_bindings(self.1)?);
                self.0.flow_fns = query_flow_and_scope(self.1)?;
                self.0.after = Some(snapshot_bindings(self.1)?);
            }
            QueryOrder::FlowThenBindings => {
                self.0.flow_fns = query_flow_and_scope(self.1)?;
                self.0.after = Some(snapshot_bindings(self.1)?);
            }
        }
        Ok(())
    }
}

const MATRIX_SRC: &str = concat!(
    "import { foo } from \"pkg\";\n",
    "type M<T> = { [K in keyof T]: K };\n",
    "export function run(a = foo(), b = a) {\n",
    "  const foo = 1;\n",
    "  try {\n",
    "    class Outer {\n",
    "      m(x = b) {\n",
    "        class Inner { v = x + foo; }\n",
    "        return new Inner();\n",
    "      }\n",
    "    }\n",
    "    return new Outer();\n",
    "  } catch (err: unknown) {\n",
    "    return err;\n",
    "  }\n",
    "}\n",
    "type U = M<{ k: number }>;\n",
);

fn check_accounting_counts<P>(
    adapter: &P,
    recorder: &CountRecorder,
    storage: &mut P::Storage,
) -> Result<(), Failure>
where
    P: SyntaxTreeOutboundPort,
{
    recorder.reset();
    let mut empty_c = MatrixConsumer::new(QueryOrder::SyntacticOnly);
    assert_eq!(
        open_session(
            adapter,
            &mut empty_c,
            storage,
            NameText::from("empty.ts"),
            ByteSlice::from(b"".as_slice()),
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(recorder.count("scoping_semantic_builds"), 0);
    assert_eq!(recorder.count("full_semantic_builds"), 0);

    recorder.reset();
    let mut rej_c = MatrixConsumer::new(QueryOrder::SyntacticOnly);
    assert_eq!(
        open_session(
            adapter,
            &mut rej_c,
            storage,
            NameText::from("bad.ts"),
            ByteSlice::from(b"const = ;".as_slice()),
        ),
        Err(WalkError::Rejected)
    );
    assert_eq!(recorder.count("scoping_semantic_builds"), 0);
    assert_eq!(recorder.count("full_semantic_builds"), 0);

    recorder.reset();
    let mut syn_c = MatrixConsumer::new(QueryOrder::SyntacticOnly);
    assert_eq!(
        open_session(
            adapter,
            &mut syn_c,
            storage,
            NameText::from("matrix.ts"),
            ByteSlice::from(MATRIX_SRC.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(recorder.count("scoping_semantic_builds"), 0);
    assert_eq!(recorder.count("full_semantic_builds"), 0);
    assert_eq!(recorder.count("cfg_builds"), 0);

    recorder.reset();
    let mut cheap_c = MatrixConsumer::new(QueryOrder::CheapFactsOnly);
    let cheap_src = b"import { used } from \"pkg\";\nconst n = 42 + 1;\nconst s = \"hi\\n\";\nconst r = /abc/g;\nconst r2 = new RegExp(\"xyz\", \"i\");\nconsole.log(n, s, r, r2);\n";
    assert_eq!(
        open_session(
            adapter,
            &mut cheap_c,
            storage,
            NameText::from("cheap.ts"),
            ByteSlice::from(cheap_src.as_slice()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(recorder.count("scoping_semantic_builds"), 0);
    assert_eq!(recorder.count("full_semantic_builds"), 0);
    assert_eq!(recorder.count("cfg_builds"), 0);

    recorder.reset();
    let mut bind_c = MatrixConsumer::new(QueryOrder::BindingsOnly);
    assert_eq!(
        open_session(
            adapter,
            &mut bind_c,
            storage,
            NameText::from("matrix.ts"),
            ByteSlice::from(MATRIX_SRC.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(recorder.count("scoping_semantic_builds"), 1);
    assert!(recorder.count("scoping_semantic_symbols") > 0);
    assert_eq!(recorder.count("full_semantic_builds"), 0);
    assert_eq!(recorder.count("cfg_builds"), 0);

    recorder.reset();
    let mut scope_c = MatrixConsumer::new(QueryOrder::ScopeOnly);
    assert_eq!(
        open_session(
            adapter,
            &mut scope_c,
            storage,
            NameText::from("matrix.ts"),
            ByteSlice::from(MATRIX_SRC.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(recorder.count("scoping_semantic_builds"), 0);
    assert_eq!(recorder.count("full_semantic_builds"), 1);
    assert_eq!(recorder.count("cfg_builds"), 1);
    Ok(())
}

fn check_cross_order_and_reset<P>(
    adapter: &P,
    recorder: &CountRecorder,
    storage: &mut P::Storage,
) -> Result<(), Failure>
where
    P: SyntaxTreeOutboundPort,
{
    recorder.reset();
    let mut order_a = MatrixConsumer::new(QueryOrder::BindingsThenFlowThenBindings);
    assert_eq!(
        open_session(
            adapter,
            &mut order_a,
            storage,
            NameText::from("matrix.ts"),
            ByteSlice::from(MATRIX_SRC.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(recorder.count("scoping_semantic_builds"), 1);
    assert_eq!(recorder.count("full_semantic_builds"), 1);
    assert_eq!(recorder.count("cfg_builds"), 1);
    assert_eq!(order_a.flow_fns, 1);
    assert_eq!(order_a.before, order_a.after);

    recorder.reset();
    let mut order_b = MatrixConsumer::new(QueryOrder::FlowThenBindings);
    assert_eq!(
        open_session(
            adapter,
            &mut order_b,
            storage,
            NameText::from("matrix.ts"),
            ByteSlice::from(MATRIX_SRC.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(recorder.count("scoping_semantic_builds"), 0);
    assert_eq!(recorder.count("full_semantic_builds"), 1);
    assert_eq!(recorder.count("cfg_builds"), 1);
    assert_eq!(order_a.before, order_b.after);

    let mut dup_c = MatrixConsumer::new(QueryOrder::SyntacticOnly);
    assert_eq!(
        open_session(
            adapter,
            &mut dup_c,
            storage,
            NameText::from("early_dup.ts"),
            ByteSlice::from(b"let dup = 1; let dup = 2;".as_slice()),
        ),
        Err(WalkError::Rejected)
    );
    let mut with_c = MatrixConsumer::new(QueryOrder::SyntacticOnly);
    assert_eq!(
        open_session(
            adapter,
            &mut with_c,
            storage,
            NameText::from("strict_with.ts"),
            ByteSlice::from(b"export const x = 1; with (x) {}".as_slice()),
        ),
        Err(WalkError::Rejected)
    );

    let mut big = String::with_capacity(600_000);
    for idx in 0..20_000_usize {
        writeln!(big, "const big_{idx} = {idx};").expect("format big");
    }
    let mut big_c = MatrixConsumer::new(QueryOrder::SyntacticOnly);
    assert_eq!(
        open_session(
            adapter,
            &mut big_c,
            storage,
            NameText::from("big.ts"),
            ByteSlice::from(big.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );
    let mut after_reset = MatrixConsumer::new(QueryOrder::BindingsThenFlowThenBindings);
    assert_eq!(
        open_session(
            adapter,
            &mut after_reset,
            storage,
            NameText::from("matrix.ts"),
            ByteSlice::from(MATRIX_SRC.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(order_a.before, after_reset.before);
    assert_eq!(order_a.after, after_reset.after);
    Ok(())
}

/// Verify R2-P1-07 early semantic measurement accounting and full 5-part cross-order identity matrix.
fn run_round3_accounting_and_consistency_matrix() -> Result<Value, Failure> {
    let recorder = CountRecorder::default();
    let adapter = oxc_tree_factory::new(recorder.clone(), UnitDecoder);
    let mut storage = adapter.storage();
    check_accounting_counts(&adapter, &recorder, &mut storage)?;
    check_cross_order_and_reset(&adapter, &recorder, &mut storage)?;
    Ok("r3_matrix_ok")
}

const ALL_SYNTAX_PROPERTIES: [SyntaxProperty; 40] = [
    SyntaxProperty::ExpressionKey,
    SyntaxProperty::ExpressionPure,
    SyntaxProperty::NumericRadix,
    SyntaxProperty::NumericValue,
    SyntaxProperty::NumericDigits,
    SyntaxProperty::NumericSuffix,
    SyntaxProperty::NumericFloat,
    SyntaxProperty::RangeStart,
    SyntaxProperty::NumericOrder,
    SyntaxProperty::RangeEnd,
    SyntaxProperty::StaticName,
    SyntaxProperty::QualifiedName,
    SyntaxProperty::NumericExact,
    SyntaxProperty::StringDecoded,
    SyntaxProperty::StringRaw,
    SyntaxProperty::StringEscaped,
    SyntaxProperty::DecorationTarget,
    SyntaxProperty::DecorationArguments,
    SyntaxProperty::DecorationItem,
    SyntaxProperty::BindingId,
    SyntaxProperty::BindingKind,
    SyntaxProperty::BindingState,
    SyntaxProperty::BindingAccess,
    SyntaxProperty::BindingReads,
    SyntaxProperty::BindingWrites,
    SyntaxProperty::ScopeId,
    SyntaxProperty::FlowReachable,
    SyntaxProperty::FlowImplicitReturn,
    SyntaxProperty::PatternStatus,
    SyntaxProperty::PatternFlags,
    SyntaxProperty::PatternCharacter,
    SyntaxProperty::PatternClass,
    SyntaxProperty::BindingDepth,
    SyntaxProperty::BindingValueReads,
    SyntaxProperty::BindingDeclaration,
    SyntaxProperty::FlowPath,
    SyntaxProperty::PatternSequence,
    SyntaxProperty::PatternIssue,
    SyntaxProperty::PatternReference,
    SyntaxProperty::BindingTarget,
];

fn run_capabilities_parity_check() -> Result<Value, Failure> {
    let provider = crate::factory::new(QuietKit);
    let caps = provider.capabilities();
    let supported_state = SyntaxPropertyMask::ALL[SyntaxProperty::StaticName];
    let unsupported_state = SyntaxPropertyMask::EMPTY[SyntaxProperty::StaticName];

    for property in ALL_SYNTAX_PROPERTIES {
        let expected = if facts::property_supported(property) == Flag::Raised {
            supported_state
        } else {
            unsupported_state
        };
        assert_eq!(
            caps.supported_properties[property], expected,
            "oxc_tree capabilities must match facts::property_supported for {property:?}"
        );
        assert_eq!(
            caps.token_properties[property], expected,
            "oxc_tree token_properties must match facts::property_supported for {property:?}"
        );
    }

    let single_state = MultiValuedFields::EMPTY[FieldCode(0_u16)];
    let multi_state = (MultiValuedFields::EMPTY | FieldCode(1_u16))[FieldCode(1_u16)];
    assert_eq!(
        caps.multi_valued_fields[FieldCode::from(Field::Arguments)],
        multi_state
    );
    assert_eq!(
        caps.multi_valued_fields[FieldCode::from(Field::Params)],
        multi_state
    );
    assert_eq!(
        caps.multi_valued_fields[FieldCode::from(Field::Callee)],
        single_state
    );
    assert_eq!(
        caps.multi_valued_fields[FieldCode::from(Field::Left)],
        single_state
    );
    assert_eq!(
        caps.static_name_raw_bytes,
        RawNameNormalization::VerbatimOrBackslashEscaped
    );
    Ok("caps_ok")
}

/// Round 3 accounting, cross-order consistency, and capability parity cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("round3_early_semantic_accounting_and_consistency_matrix"),
        word: Word::Succeeds,
        input: || run_round3_accounting_and_consistency_matrix,
        expect: Expect::Value("r3_matrix_ok"),
    },
    Case {
        name: CaseName("oxc_tree_capabilities_match_property_support_and_multi_valued_fields"),
        word: Word::Succeeds,
        input: || run_capabilities_parity_check,
        expect: Expect::Value("caps_ok"),
    },
];

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| input());
}
