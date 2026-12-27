//! Contract and adversarial regression proofs for `SyntaxTreeOxcTreeAdapter`.

mod regressions;
mod round2;
mod round3;
mod round3_matrix;
mod round4_r2;
mod round4_r4;

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::concepts::decoded::types::{DecodedText, FloatBits, FloatBuffer};
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, FlowEdge, FlowEnd, PatternStatus, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, OperatorTag, TokenSelection};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, MeasurementCount, NameText, OutcomeName, PointName,
    Position, PropertyId, SyntaxAcceptance, SyntaxProperty,
};
use std::sync::{Arc, Mutex};

/// Simple numeric exactness decoder for unit tests.
#[derive(Clone, Copy)]
struct UnitDecoder;

impl DecodedServicePort for UnitDecoder {
    fn exact_digits(&self, _written: NameText<'_>, _bits: FloatBits) -> Flag {
        Flag::Raised
    }

    fn binary64_text<'b>(&self, _bits: FloatBits, _buffer: &'b mut FloatBuffer) -> NameText<'b> {
        NameText::from("0")
    }

    fn decoded_at<'e>(&self, _elements: &'e Elements, _position: Position) -> DecodedText<'e> {
        DecodedText::Unrecorded
    }

    fn property_at<'e>(
        &self,
        _elements: &'e Elements,
        _position: Position,
        _property: PropertyId,
    ) -> DecodedText<'e> {
        DecodedText::Unrecorded
    }
}

/// Recorder capturing entered instrumentation point names.
#[derive(Clone, Default)]
struct PointRecorder(Arc<Mutex<Vec<&'static str>>>);

impl Instruments for PointRecorder {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        self.0
            .lock()
            .expect("lock recorder")
            .push(<&str>::from(point));
    }

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Bind a session through `SyntaxTreeOutboundPort` without naming concrete session types.
fn open_outbound<P, C>(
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
    let mut session = P::Session::from((adapter, consumer, storage));
    session.open_tree(file, source)
}

/// Collect all nodes in preorder with their `NodeFacts`.
fn collect_nodes<T>(tree: &T) -> Vec<(T::Node, NodeFacts)>
where
    T: SyntaxTreeServicePort,
{
    let mut stack = vec![tree.root()];
    let mut children = Vec::new();
    let mut seen = Vec::new();
    while let Some(node) = stack.pop() {
        let facts = tree.node(node);
        seen.push((node, facts));
        children.clear();
        tree.children(node, &mut children);
        for &child in children.iter().rev() {
            stack.push(child);
        }
    }
    seen
}

/// Tree consumer exercising template order, purity, shadowed `RegExp`, bindings, and CFG.
struct DeepCheckConsumer {
    /// Summary string checked against independent expectations.
    summary: String,
}

/// Bound walk session for `DeepCheckConsumer`.
struct DeepCheckWalk<'a, T>(&'a mut DeepCheckConsumer, &'a T);

impl<'a, T> From<(&'a mut DeepCheckConsumer, &'a T)> for DeepCheckWalk<'a, T> {
    fn from((consumer, tree): (&'a mut DeepCheckConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

pub(super) struct NoopLex;
impl<'a, C, L> From<(&'a mut C, &'a L)> for NoopLex {
    fn from((_, _): (&'a mut C, &'a L)) -> Self {
        Self
    }
}
impl TreeWalkServicePort for NoopLex {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

macro_rules! noop_lexical_walk {
    () => {
        type LexicalWalk<
            'a,
            L: ryo_language::walk::concepts::syntax_tree::interface::LexicalFileServicePort + 'a,
        >
            = super::NoopLex
        where
            Self: 'a;
    };
}
pub(super) use noop_lexical_walk;

impl TreeConsumerServicePort for DeepCheckConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = DeepCheckWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

/// Verify template literal interleaved quasi/expression ordering and token slicing.
fn verify_templates<T>(tree: &T, seen: &[(T::Node, NodeFacts)])
where
    T: SyntaxTreeServicePort,
{
    let tpl_kind = syntax_types::kind_bits(Kind::Node(Node::TemplateLiteral));
    let quasi_kind = syntax_types::kind_bits(Kind::Node(Node::TemplateElement));
    let mut children = Vec::new();
    let mut tpl_fields = Vec::new();
    for &(node, facts) in seen {
        if facts.kind == tpl_kind {
            children.clear();
            tree.children(node, &mut children);
            for &child in &children {
                tpl_fields.push(tree.node(child).field);
            }
        }
        if facts.kind == quasi_kind {
            let mut toks = Vec::new();
            tree.tokens(node, TokenSelection::All, &mut toks);
            assert_ne!(toks.len(), 0);
        }
    }
    assert_eq!(
        tpl_fields,
        vec![
            FieldCode::from(Field::Quasis),
            FieldCode::from(Field::Expressions),
            FieldCode::from(Field::Quasis),
        ]
    );
}

/// Verify purity (including deferred class fields), operator tags, shadowed `RegExp`, bindings, and CFG.
fn verify_semantics<T>(tree: &T, seen: &[(T::Node, NodeFacts)]) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let unary_kind = syntax_types::kind_bits(Kind::Node(Node::UnaryExpression));
    let arrow_kind = syntax_types::kind_bits(Kind::Node(Node::ArrowFunctionExpression));
    let import_kind = syntax_types::kind_bits(Kind::Node(Node::ImportExpression));
    let class_kind = syntax_types::kind_bits(Kind::Node(Node::ClassExpression));
    let binary_kind = syntax_types::kind_bits(Kind::Node(Node::BinaryExpression));
    let new_kind = syntax_types::kind_bits(Kind::Node(Node::NewExpression));
    let ret_kind = syntax_types::kind_bits(Kind::Node(Node::ReturnStatement));
    let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));

    let mut delete_pure = None;
    let mut import_pure = None;
    let mut arrow_pure = None;
    let mut class_pure = None;
    let mut binary_tag = None;
    let mut regexp_statuses = Vec::new();
    let mut unreachable_seen = false;
    let mut binding_ok = false;
    let mut paren_alias = None;

    for &(node, facts) in seen {
        if facts.kind == unary_kind {
            delete_pure = Some(tree.fact(node, SyntaxProperty::ExpressionPure)?);
        } else if facts.kind == import_kind {
            import_pure = Some(tree.fact(node, SyntaxProperty::ExpressionPure)?);
        } else if facts.kind == arrow_kind {
            arrow_pure = Some(tree.fact(node, SyntaxProperty::ExpressionPure)?);
        } else if facts.kind == class_kind {
            class_pure = Some(tree.fact(node, SyntaxProperty::ExpressionPure)?);
        } else if facts.kind == binary_kind {
            binary_tag = Some(facts.tag);
        } else if facts.kind == new_kind {
            regexp_statuses.push(tree.fact(node, SyntaxProperty::PatternStatus)?);
        } else if facts.kind == ret_kind {
            if tree.fact(node, SyntaxProperty::FlowReachable)? == SyntaxValue::Number(0_i64.into())
            {
                unreachable_seen = true;
            }
        } else if facts.kind == ident_kind {
            let name = tree.fact(node, SyntaxProperty::StaticName)?;
            if name == SyntaxValue::Text("a".into())
                && tree.fact(node, SyntaxProperty::BindingAccess)?
                    == SyntaxValue::BindingAccess(BindingAccess::Read)
            {
                binding_ok |= tree.fact(node, SyntaxProperty::BindingState)?
                    == SyntaxValue::BindingState(BindingState::UniqueDeclaration);
            }
            if name == SyntaxValue::Text("p".into())
                && tree.fact(node, SyntaxProperty::BindingAccess)?
                    == SyntaxValue::BindingAccess(BindingAccess::Read)
            {
                paren_alias = Some(tree.fact(node, SyntaxProperty::StringDecoded)?);
            }
        } else {
            // Other node kinds are checked by dedicated regression consumers.
        }
    }

    assert!(!tree.flow_region(tree.root())?.graph.blocks.is_empty());
    assert_eq!(delete_pure, Some(SyntaxValue::Number(0_i64.into())));
    assert_eq!(import_pure, Some(SyntaxValue::Number(0_i64.into())));
    assert_eq!(arrow_pure, Some(SyntaxValue::Number(1_i64.into())));
    assert_eq!(class_pure, Some(SyntaxValue::Number(1_i64.into())));
    assert!(matches!(binary_tag, Some(OperatorTag::Kind(_))));
    assert_eq!(
        regexp_statuses,
        vec![
            SyntaxValue::PatternStatus(PatternStatus::Valid),
            SyntaxValue::PatternStatus(PatternStatus::Valid),
            SyntaxValue::Absent,
            SyntaxValue::Absent,
            SyntaxValue::PatternStatus(PatternStatus::MalformedFlags),
        ]
    );
    assert!(unreachable_seen);
    assert!(binding_ok);
    assert_eq!(paren_alias, Some(SyntaxValue::Absent));
    Ok(())
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DeepCheckWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let seen = collect_nodes(self.1);
        verify_templates(self.1, &seen);
        verify_semantics(self.1, &seen)?;
        self.0.summary = String::from("ok");
        Ok(())
    }
}

/// Consumer checking shorthand destructuring, shorthand object regex query order, JSX/property tokens, and CFG finally edges.
struct AdversarialConsumer {
    /// Summary string checked against independent expectations.
    summary: String,
}

/// Bound walk session for `AdversarialConsumer`.
struct AdversarialWalk<'a, T>(&'a mut AdversarialConsumer, &'a T);

impl<'a, T> From<(&'a mut AdversarialConsumer, &'a T)> for AdversarialWalk<'a, T> {
    fn from((consumer, tree): (&'a mut AdversarialConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for AdversarialConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = AdversarialWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

/// Verify shorthand object regex cache isolation and `ESTree` destructuring children.
fn verify_shorthand_and_destructuring<T>(
    tree: &T,
    seen: &[(T::Node, NodeFacts)],
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let prop_kind = syntax_types::kind_bits(Kind::Node(Node::Property));
    let assign_pat_kind = syntax_types::kind_bits(Kind::Node(Node::AssignmentPattern));
    let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
    let mut children = Vec::new();
    let mut checked_shorthand_regex = false;
    let mut checked_destr_plain = false;
    let mut checked_destr_default = false;

    for &(node, facts) in seen {
        if facts.kind != prop_kind {
            continue;
        }
        children.clear();
        tree.children(node, &mut children);
        if children.len() != 2 {
            continue;
        }
        let first = tree.node(children[0]);
        let second = tree.node(children[1]);
        // In `{ r }` (shorthand object literal), query value FIRST, then key: key MUST stay Absent!
        if first.field == FieldCode::from(Field::Key)
            && second.field == FieldCode::from(Field::Value)
            && first.span == second.span
            && tree.fact(children[0], SyntaxProperty::StaticName)? == SyntaxValue::Text("r".into())
        {
            let val_status = tree.fact(children[1], SyntaxProperty::PatternStatus)?;
            let key_status = tree.fact(children[0], SyntaxProperty::PatternStatus)?;
            assert_eq!(val_status, SyntaxValue::PatternStatus(PatternStatus::Valid));
            assert_eq!(key_status, SyntaxValue::Absent);
            checked_shorthand_regex = true;
        }
        // In `({ x } = obj)`: Key=Identifier (non-binding), Value=Identifier (binding write).
        if first.field == FieldCode::from(Field::Key)
            && second.field == FieldCode::from(Field::Value)
            && first.kind == ident_kind
            && second.kind == ident_kind
            && tree.fact(children[0], SyntaxProperty::StaticName)? == SyntaxValue::Text("x".into())
        {
            assert_eq!(
                tree.fact(children[0], SyntaxProperty::BindingAccess)?,
                SyntaxValue::Absent
            );
            assert_eq!(
                tree.fact(children[1], SyntaxProperty::BindingAccess)?,
                SyntaxValue::BindingAccess(BindingAccess::Write)
            );
            checked_destr_plain = true;
        }
        // In `({ y = 1 } = obj)`: Key=Identifier, Value=AssignmentPattern(Left=Identifier, Right=Literal).
        if first.field == FieldCode::from(Field::Key)
            && second.field == FieldCode::from(Field::Value)
            && second.kind == assign_pat_kind
        {
            let mut pat_children = Vec::new();
            tree.children(children[1], &mut pat_children);
            assert_eq!(pat_children.len(), 2);
            assert_eq!(
                tree.node(pat_children[0]).field,
                FieldCode::from(Field::Left)
            );
            assert_eq!(
                tree.node(pat_children[1]).field,
                FieldCode::from(Field::Right)
            );
            checked_destr_default = true;
        }
    }
    assert!(checked_shorthand_regex);
    assert!(checked_destr_plain);
    assert!(checked_destr_default);
    Ok(())
}

/// Verify direct contextual JSX/property token kinds (zero duplicate spans) and CFG `finally`.
fn verify_tokens_and_cfg<T>(tree: &T) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let fn_kind = syntax_types::kind_bits(Kind::Node(Node::FunctionDeclaration));
    let mut fn_node = tree.root();
    let mut all_tokens = Vec::new();
    let mut stack = vec![tree.root()];
    let mut children = Vec::new();
    while let Some(node) = stack.pop() {
        if tree.node(node).kind == fn_kind {
            fn_node = node;
        }
        tree.tokens(node, TokenSelection::All, &mut all_tokens);
        children.clear();
        tree.children(node, &mut children);
        for child in children.iter().rev().copied() {
            stack.push(child);
        }
    }
    let jsx_ident = syntax_types::kind_bits(Kind::Token(Token::JsxIdentifier));
    let jsx_text = syntax_types::kind_bits(Kind::Token(Token::JsxText));
    let ident_tok = syntax_types::kind_bits(Kind::Token(Token::Identifier));
    assert!(all_tokens.iter().any(|tok| tok.kind == jsx_ident));
    assert!(all_tokens.iter().any(|tok| tok.kind == jsx_text));
    // `obj.default` refines `default` keyword to Identifier.
    let default_tok = all_tokens.iter().find(|tok| {
        u32::from(tok.span.end) - u32::from(tok.span.start) == 7 && tok.kind == ident_tok
    });
    assert!(default_tok.is_some());
    // Root direct tokens must NOT flood child-subtree JSX tokens.
    let mut root_tokens = Vec::new();
    tree.tokens(tree.root(), TokenSelection::All, &mut root_tokens);
    assert!(!root_tokens.iter().any(|tok| tok.kind == jsx_ident));
    assert!(!root_tokens.iter().any(|tok| tok.kind == jsx_text));

    let region = tree.flow_region(fn_node)?;
    let flow = &region.graph;
    assert!(flow.blocks.iter().any(|blk| blk.end == FlowEnd::Empty));
    assert!(
        flow.blocks
            .iter()
            .any(|blk| blk.edges.iter().any(|(edge, _)| *edge == FlowEdge::Control))
    );
    Ok(())
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for AdversarialWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let seen = collect_nodes(self.1);
        verify_shorthand_and_destructuring(self.1, &seen)?;
        verify_tokens_and_cfg(self.1)?;
        self.0.summary = String::from("adversarial_ok");
        Ok(())
    }
}

/// Consumer that walks the whole AST without touching any lazy semantic/CFG/comment/token method.
struct DormancyConsumer(usize);

/// Bound walk session for `DormancyConsumer`.
struct DormancyWalk<'a, T>(&'a mut DormancyConsumer, &'a T);

impl<'a, T> From<(&'a mut DormancyConsumer, &'a T)> for DormancyWalk<'a, T> {
    fn from((consumer, tree): (&'a mut DormancyConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for DormancyConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = DormancyWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DormancyWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut buf = Vec::new();
        while let Some(node) = stack.pop() {
            let facts = self.1.node(node);
            assert!(facts.span.start <= facts.span.end);
            self.0.0 += 1;
            buf.clear();
            self.1.children(node, &mut buf);
            for &child in buf.iter().rev() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

type Input = fn() -> Result<&'static str, WalkError>;
type Value = &'static str;
type Failure = WalkError;

fn run_deep_facts() -> Result<&'static str, WalkError> {
    let adapter = super::factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let mut consumer = DeepCheckConsumer {
        summary: String::new(),
    };
    let src = br#"
const a = 1 + 2;
const p = ("abc");
const used = p;
const s = `hi ${a}!`;
delete (globalThis as any).x;
const mod = import("./m");
const fnRef = () => { console.log(a); };
const cls = class { field = console.log(a); };
const r1 = new RegExp("abc", "g");
function shadow(dyn: string) {
    class RegExp {}
    const window = { RegExp };
    const r2 = new RegExp("abc");
    const r3 = new window.RegExp("abc");
    const r4 = new globalThis.RegExp(dyn);
    const r5 = new globalThis.RegExp(dyn, "zz");
    return [r2, r3, r4, r5];
    return 42;
}
"#;
    let status = open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("deep.ts"),
        ByteSlice::from(src.as_slice()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(consumer.summary, "ok");
    Ok("ok")
}

fn run_adversarial_regressions() -> Result<&'static str, WalkError> {
    let adapter = super::factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let mut consumer = AdversarialConsumer {
        summary: String::new(),
    };
    let src = br#"
const r = /abc/;
const o = { r };
let x = 0, y = 0;
({ x } = { x: 1 });
({ y = 1 } = {});
const el = <Foo title="hello" />;
const kw = o.default;
function cfgCheck(cond: boolean) {
    while (cond) {
        try {
            if (cond) { break; }
            return;
        } finally {
            console.log(kw, el, x, y);
        }
    }
}
"#;
    let status = open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("regress.tsx"),
        ByteSlice::from(src.as_slice()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(consumer.summary, "adversarial_ok");
    Ok("adversarial_ok")
}

fn run_lazy_dormancy() -> Result<&'static str, WalkError> {
    let recorder = PointRecorder::default();
    let adapter = super::factory::new(recorder.clone(), UnitDecoder);
    let mut storage = adapter.storage();
    let mut consumer = DormancyConsumer(0);
    let src = b"export function f(x: number): number { return x + 1; }\n";
    let status = open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("pure.ts"),
        ByteSlice::from(src.as_slice()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert!(consumer.0 > 5);
    let points = recorder.0.lock().expect("lock recorder");
    assert_eq!(points.len(), 3);
    assert_eq!(points[0].rsplit('.').next(), Some("storage"));
    assert_eq!(points[1].rsplit('.').next(), Some("dialect"));
    assert_eq!(points[2].rsplit('.').next(), Some("parse"));
    Ok("dormant")
}

fn run_syntax_error() -> Result<&'static str, WalkError> {
    let adapter = super::factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let mut consumer = DormancyConsumer(0);
    match open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("broken.ts"),
        ByteSlice::from(b"const = ;".as_slice()),
    ) {
        Ok(
            SyntaxAcceptance::Accepted
            | SyntaxAcceptance::Rejected
            | SyntaxAcceptance::Undetermined,
        ) => Ok("unexpected"),
        Err(err) => Err(err),
    }
}

/// Behavioral cases specific to `SyntaxTreeOxcTreeAdapter`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("deep_estree_facts_purity_shadowed_regexp_and_cfg"),
        word: Word::Succeeds,
        input: || run_deep_facts,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("adversarial_destructuring_shorthand_tokens_and_finally_cfg"),
        word: Word::Succeeds,
        input: || run_adversarial_regressions,
        expect: Expect::Value("adversarial_ok"),
    },
    Case {
        name: CaseName("lazy_semantic_and_cfg_remain_dormant_when_unqueried"),
        word: Word::Succeeds,
        input: || run_lazy_dormancy,
        expect: Expect::Value("dormant"),
    },
    Case {
        name: CaseName("token_ownership_and_contextual_bitset_invariants"),
        word: Word::Succeeds,
        input: || regressions::run_token_ownership_regressions,
        expect: Expect::Value("ownership_ok"),
    },
    Case {
        name: CaseName("malformed_typescript_is_rejected"),
        word: Word::Refuses,
        input: || run_syntax_error,
        expect: Expect::Error(WalkError::Rejected),
    },
    Case {
        name: CaseName("parse_syntax_errors_rejected_without_eager_semantic"),
        word: Word::Succeeds,
        input: || regressions::run_parse_syntax_errors,
        expect: Expect::Value("parse_syntax_ok"),
    },
    Case {
        name: CaseName("qualified_name_resolves_imports_and_respects_shadowing"),
        word: Word::Succeeds,
        input: || regressions::run_qualified_name_imports,
        expect: Expect::Value("qname_ok"),
    },
    Case {
        name: CaseName("round2_declarations_tokens_holes_and_wide_module"),
        word: Word::Succeeds,
        input: || round2::run_round2_declarations_tokens_and_holes,
        expect: Expect::Value("round2_ok"),
    },
    Case {
        name: CaseName("round2_dormancy_and_preorder_matrix"),
        word: Word::Succeeds,
        input: || round2::run_round2_dormancy_and_preorder_matrix,
        expect: Expect::Value("matrix_ok"),
    },
    Case {
        name: CaseName("round3_token_masks_and_shorthand_ownership"),
        word: Word::Succeeds,
        input: || round3::run_round3_token_masks_and_shorthand,
        expect: Expect::Value("r3_tokens_ok"),
    },
    Case {
        name: CaseName("round3_mapped_types_purity_and_chain_scaling"),
        word: Word::Succeeds,
        input: || round3::run_round3_mapped_purity_and_chains,
        expect: Expect::Value("r3_mapped_chain_ok"),
    },
    Case {
        name: CaseName("round3_early_semantic_accounting_and_consistency_matrix"),
        word: Word::Succeeds,
        input: || round3_matrix::run_round3_accounting_and_consistency_matrix,
        expect: Expect::Value("r3_matrix_ok"),
    },
];

#[test]
fn succeeds() {
    crate::outbound::syntax_tree::fixtures::contract::check(&super::factory::new(
        QuietKit,
        UnitDecoder,
    ));
    cases::run(CASES, Word::Succeeds, |input| input());
    cases::run(CASES, Word::Refuses, |input| input());
}
