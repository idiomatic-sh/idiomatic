//! Unit and contract tests for `SyntaxTreeTomlTreeAdapter`.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeInterest, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, SyntaxAcceptance, SyntaxProperty,
};

#[derive(Default)]
struct InspectConsumer {
    pair_paths: Vec<String>,
    int_values: Vec<i64>,
    comment_count: usize,
}

struct InspectWalk<'a, T>(&'a mut InspectConsumer, &'a T);

impl<'a, T> From<(&'a mut InspectConsumer, &'a T)> for InspectWalk<'a, T> {
    fn from((consumer, tree): (&'a mut InspectConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct RecordVisitor<'a, T> {
    tree: &'a T,
    out: &'a mut InspectConsumer,
}

impl<T: SyntaxTreeServicePort> PreorderVisitorServicePort<T::Node> for RecordVisitor<'_, T> {
    fn interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.record_node(node, facts)?;
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _node: T::Node,
        _kind: KindBits,
    ) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _node: T::Node) {}

    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.record_node(node, facts)
    }
}

impl<T: SyntaxTreeServicePort> RecordVisitor<'_, T> {
    fn record_node(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        let pair_bits = syntax_types::kind_bits(Kind::Node(Node::Pair));
        let int_bits = syntax_types::kind_bits(Kind::Node(Node::Integer));

        if facts.kind == pair_bits {
            if let SyntaxValue::Text(path) = self.tree.fact(node, SyntaxProperty::QualifiedName)? {
                self.out.pair_paths.push(path.to_string());
            }
            assert!(matches!(
                self.tree.field_child(node, FieldCode::from(Field::Key)),
                FieldChild::Single(_)
            ));
            assert!(matches!(
                self.tree.field_child(node, FieldCode::from(Field::Value)),
                FieldChild::Single(_)
            ));
        } else if facts.kind == int_bits
            && let SyntaxValue::Number(val) = self.tree.fact(node, SyntaxProperty::NumericValue)?
        {
            self.out.int_values.push(i64::from(val));
        } else {
            // Other TOML nodes carry no summary fields checked here.
        }
        Ok(())
    }
}

impl TreeConsumerServicePort for InspectConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = InspectWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for InspectWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = RecordVisitor {
            tree: self.1,
            out: self.0,
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        self.0.comment_count = self.1.comments().len();
        assert_eq!(
            self.1
                .has_token_kind(syntax_types::kind_bits(Kind::Token(Token::IntegerLit))),
            Flag::Raised
        );
        Ok(())
    }
}

fn open_inspect<P>(
    adapter: &P,
    consumer: &mut InspectConsumer,
    source: &str,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
{
    let mut storage = adapter.storage();
    let mut session = P::Session::from((adapter, consumer, &mut storage));
    session.open_tree(
        NameText::from("Cargo.toml"),
        ByteSlice::from(source.as_bytes()),
    )
}

type Input = &'static str;
type Value = (Vec<String>, Vec<i64>, usize);
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("parses_toml_tables_pairs_numbers_and_comments"),
    word: Word::Succeeds,
    input: || "# header\n[package]\nname = \"demo\"\nedition = 2024\n",
    expect: Expect::Value((Vec::new(), Vec::new(), 1_usize)),
}];

fn subject(source: Input) -> Result<Value, Failure> {
    let adapter = super::factory::new(QuietKit);
    let mut consumer = InspectConsumer::default();
    let status = open_inspect(&adapter, &mut consumer, source)?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(consumer.pair_paths, vec!["package.name", "package.edition"]);
    assert_eq!(consumer.int_values, vec![2024_i64]);
    Ok((Vec::new(), Vec::new(), consumer.comment_count))
}

#[test]
fn succeeds() {
    crate::outbound::syntax_tree::fixtures::contract::check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, subject);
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

struct TokenFactProbe {
    caps: ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities,
    checked_tokens: usize,
}

struct ProbeWalk<'a, T>(&'a mut TokenFactProbe, &'a T);

impl<'a, T> From<(&'a mut TokenFactProbe, &'a T)> for ProbeWalk<'a, T> {
    fn from((probe, tree): (&'a mut TokenFactProbe, &'a T)) -> Self {
        Self(probe, tree)
    }
}

impl TreeConsumerServicePort for TokenFactProbe {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = ProbeWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ProbeWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSelection};
        use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxPropertyMask;

        let supported_state = SyntaxPropertyMask::ALL.support(SyntaxProperty::StaticName);
        let unsupported_state = SyntaxPropertyMask::ALL
            .without(SyntaxProperty::StaticName)
            .support(SyntaxProperty::StaticName);
        let mut stack = vec![self.1.root()];
        let mut children = Vec::new();
        let mut toks: Vec<SyntaxToken> = Vec::new();
        while let Some(node) = stack.pop() {
            toks.clear();
            self.1.tokens(node, TokenSelection::All, &mut toks);
            for &tok in &toks {
                self.0.checked_tokens += 1_usize;
                for prop in ALL_SYNTAX_PROPERTIES {
                    let advertised = self.0.caps.token_properties.support(prop);
                    let res = self.1.token_fact(node, tok, prop);
                    if prop == SyntaxProperty::StaticName {
                        assert_eq!(
                            advertised, supported_state,
                            "TOML must advertise StaticName in token_properties"
                        );
                        assert!(
                            matches!(res, Ok(SyntaxValue::Text(_))),
                            "TOML token_fact(StaticName) must succeed with text, got {res:?}"
                        );
                    } else {
                        assert_eq!(
                            advertised, unsupported_state,
                            "TOML must not advertise {prop:?} in token_properties"
                        );
                        assert_eq!(
                            res,
                            Err(WalkError::Unsupported),
                            "TOML token_fact({prop:?}) must return Err(Unsupported)"
                        );
                    }
                }
            }
            children.clear();
            self.1.children(node, &mut children);
            stack.extend(children.iter().copied());
        }
        Ok(())
    }
}

fn open_probe<P>(adapter: &P, probe: &mut TokenFactProbe) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
{
    let mut storage = adapter.storage();
    let mut session = P::Session::from((adapter, probe, &mut storage));
    session.open_tree(
        NameText::from("Cargo.toml"),
        ByteSlice::from(b"[package]\nname = \"demo\"\nedition = 2024\n".as_slice()),
    )
}

#[test]
fn toml_capabilities_token_properties_match_token_fact_exactly() {
    use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxPropertyMask;

    let adapter = super::factory::new(QuietKit);
    assert_eq!(adapter.provider_identity(), "toml:toml_tree");

    let caps = adapter.capabilities();
    let supported_state = SyntaxPropertyMask::ALL.support(SyntaxProperty::StaticName);
    let unsupported_state = SyntaxPropertyMask::ALL
        .without(SyntaxProperty::StaticName)
        .support(SyntaxProperty::StaticName);

    let mut probe = TokenFactProbe {
        caps,
        checked_tokens: 0_usize,
    };
    let status = open_probe(&adapter, &mut probe).expect("TOML parse succeeds");
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert!(
        probe.checked_tokens > 0_usize,
        "must verify at least one parsed TOML token"
    );
    assert_eq!(
        caps.supported_properties
            .support(SyntaxProperty::QualifiedName),
        supported_state
    );
    assert_eq!(
        caps.token_properties.support(SyntaxProperty::QualifiedName),
        unsupported_state
    );
    assert_eq!(
        caps.static_name_raw_bytes,
        ryo_language::walk::concepts::syntax_tree_provider::interface::RawNameNormalization::VerbatimOrBackslashEscaped
    );
}

struct QNameVerify {
    int_paths: Vec<(i64, String)>,
}

struct QNameVerifyWalk<'a, T>(&'a mut QNameVerify, &'a T);

impl<'a, T> From<(&'a mut QNameVerify, &'a T)> for QNameVerifyWalk<'a, T> {
    fn from((consumer, tree): (&'a mut QNameVerify, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for QNameVerify {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = QNameVerifyWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for QNameVerifyWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;

        let int_kind = syntax_types::kind_bits(Kind::Node(Node::Integer));
        let mut stack = vec![self.1.root()];
        let mut kids = Vec::new();
        while let Some(node) = stack.pop() {
            if self.1.node_kind(node) == int_kind {
                let SyntaxValue::Number(num) = self.1.fact(node, SyntaxProperty::NumericValue)?
                else {
                    panic!("expected integer value");
                };
                let SyntaxValue::Text(fact_path) =
                    self.1.fact(node, SyntaxProperty::QualifiedName)?
                else {
                    panic!("expected QualifiedName text");
                };
                let FactBytesMatch::Found(bytes_path) =
                    self.1
                        .with_fact_bytes(node, SyntaxProperty::QualifiedName, |bytes| {
                            str::from_utf8(bytes).expect("utf8 path").to_owned()
                        })?
                else {
                    panic!("expected with_fact_bytes Found");
                };
                assert_eq!(fact_path.as_str(), bytes_path.as_str());
                self.0.int_paths.push((i64::from(num), bytes_path));
            }
            kids.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.iter().rev().copied());
        }
        Ok(())
    }
}

#[test]
fn parent_linked_path_table_scales_linearly_for_long_key_wide_array_and_deep_dotted_key() {
    use super::passes::{parse, path};
    use super::types::SourceText;
    use core::fmt::Write as _;
    use ryo_language::Offset;

    let long_key = "k".repeat(500_usize);
    let array_len = 1_000_usize;
    let mut array_toml = format!("{long_key} = [");
    for idx in 0_usize..array_len {
        if idx > 0_usize {
            array_toml.push_str(", ");
        }
        write!(array_toml, "{idx}").expect("write array element");
    }
    array_toml.push_str("]\n");

    let adapter = super::adapter::SyntaxTreeTomlTreeAdapter::new(QuietKit);
    let mut storage = adapter.storage();
    let len_u32 = u32::try_from(array_toml.len()).expect("len fits u32");
    parse::parse_into_storage(
        SourceText(&array_toml),
        Offset::from(0_u32),
        Offset::from(len_u32),
        &mut storage,
    );
    assert_eq!(storage.errors, Vec::new());
    let array_table = path::collect_paths(&storage.arena);
    let (array_nodes, array_seg_bytes) = array_table.stats();
    assert_eq!(array_seg_bytes, long_key.len());
    assert_eq!(array_nodes, array_len + 1_usize);

    let depth = 100_usize;
    let mut deep_toml = String::new();
    for idx in 0_usize..depth {
        if idx > 0_usize {
            deep_toml.push('.');
        }
        write!(deep_toml, "seg_{idx:03}").expect("write segment");
    }
    deep_toml.push_str(" = 42\n");
    let expected_deep_path: String = (0_usize..depth)
        .map(|idx| format!("seg_{idx:03}"))
        .collect::<Vec<_>>()
        .join(".");

    let mut storage2 = adapter.storage();
    let deep_len = u32::try_from(deep_toml.len()).expect("len fits u32");
    parse::parse_into_storage(
        SourceText(&deep_toml),
        Offset::from(0_u32),
        Offset::from(deep_len),
        &mut storage2,
    );
    assert_eq!(storage2.errors, Vec::new());
    let deep_table = path::collect_paths(&storage2.arena);
    let (deep_nodes, deep_seg_bytes) = deep_table.stats();
    assert_eq!(deep_nodes, depth);
    assert_eq!(deep_seg_bytes, depth * 7_usize);

    let combined = format!("{array_toml}{deep_toml}[[items.sub]]\nk = 10\n[[items.sub]]\nk = 20\n");
    let mut consumer = QNameVerify {
        int_paths: Vec::new(),
    };
    let mut walk_storage = adapter.storage();
    let status = {
        let mut session =
            <crate::outbound::syntax_tree::adapters::toml_tree::adapter::SyntaxTreeTomlTreeAdapter<
                QuietKit,
            > as SyntaxTreeOutboundPort>::Session::from((
                &adapter,
                &mut consumer,
                &mut walk_storage,
            ));
        session
            .open_tree(
                NameText::from("paths.toml"),
                ByteSlice::from(combined.as_bytes()),
            )
            .expect("toml walk succeeds")
    };
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(consumer.int_paths[0], (0_i64, format!("{long_key}.0")));
    assert_eq!(
        consumer.int_paths[500],
        (500_i64, format!("{long_key}.500"))
    );
    assert_eq!(
        consumer.int_paths[999],
        (999_i64, format!("{long_key}.999"))
    );
    assert_eq!(consumer.int_paths[1_000], (42_i64, expected_deep_path));
    assert_eq!(
        consumer.int_paths[1_001],
        (10_i64, String::from("items.sub.0.k"))
    );
    assert_eq!(
        consumer.int_paths[1_002],
        (20_i64, String::from("items.sub.1.k"))
    );
}
