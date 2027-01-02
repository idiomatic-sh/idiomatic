//! Round 3 adversarial regression tests for `oxc_tree` token masks, shorthand ownership,
//! mapped-type declarations, canonical expression purity, and O(N) initializer chain scaling.

use super::super::factory as oxc_tree_factory;
use super::adapter_probe_test::{self, NoopLex, UnitDecoder};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, PatternStatus, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK, KindMask, NodeList, NodeLookup, SemanticEdge, SyntaxTokenList, TokenSelection,
    TokenSignificance,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, SyntaxAcceptance, SyntaxProperty,
};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

type Input = fn() -> Result<&'static str, WalkError>;
type Value = &'static str;
type Failure = WalkError;

/// Differential consumer checking token masks, filtered vs full streams, and physical span uniqueness.
struct DiffTokenConsumer<'a> {
    src: &'a str,
    mask: KindMask,
    tokens: Vec<(KindBits, ByteSpan)>,
}

struct DiffTokenWalk<'a, 's, T>(&'a mut DiffTokenConsumer<'s>, &'a T);

impl<'a, 's, T> From<(&'a mut DiffTokenConsumer<'s>, &'a T)> for DiffTokenWalk<'a, 's, T> {
    fn from((consumer, tree): (&'a mut DiffTokenConsumer<'s>, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl<'s> TreeConsumerServicePort for DiffTokenConsumer<'s> {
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
        = DiffTokenWalk<'a, 's, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DiffTokenWalk<'_, '_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let check_kinds = [
            Kind::Token(Token::Identifier),
            Kind::Token(Token::Boolean),
            Kind::Token(Token::Null),
            Kind::Token(Token::JsxIdentifier),
            Kind::Token(Token::JsxText),
            Kind::Token(Token::Keyword),
            Kind::Token(Token::Punctuator),
            Kind::Token(Token::Numeric),
            Kind::Token(Token::String),
            Kind::Token(Token::Template),
            Kind::Token(Token::RegularExpression),
            Kind::Token(Token::PrivateIdentifier),
        ];
        let mut union_mask = EMPTY_KIND_MASK;
        let mut seen_spans: HashSet<(u32, u32)> = HashSet::new();
        let mut all_toks = SyntaxTokenList(Vec::new());
        let mut filtered_toks = SyntaxTokenList(Vec::new());
        let mut sig_toks = SyntaxTokenList(Vec::new());
        for (node, _) in adapter_probe_test::collect_nodes(self.1) {
            all_toks.0.clear();
            self.1.tokens(node, TokenSelection::All, &mut all_toks);
            for tok in &all_toks.0 {
                union_mask.extend([tok.kind]);
                let pair = (u32::from(tok.span.start), u32::from(tok.span.end));
                assert!(
                    seen_spans.insert(pair),
                    "duplicate physical token ownership at {:?} (`{}`) in `{}`",
                    pair,
                    self.0
                        .src
                        .get(
                            usize::try_from(pair.0).unwrap_or(0)
                                ..usize::try_from(pair.1).unwrap_or(0),
                        )
                        .unwrap_or_default(),
                    self.0.src
                );
                self.0.tokens.push((tok.kind, tok.span));
            }
            sig_toks.0.clear();
            self.1
                .tokens(node, TokenSelection::SignificantOnly, &mut sig_toks);
            let expected_sig: Vec<_> = all_toks
                .0
                .iter()
                .copied()
                .filter(|tok| tok.significance == TokenSignificance::Significant)
                .collect();
            assert_eq!(
                sig_toks.0, expected_sig,
                "SignificantOnly must match filtering All"
            );
            for kind in check_kinds {
                let bits = syntax_types::kind_bits(kind);
                let mut only_mask = EMPTY_KIND_MASK;
                only_mask.extend([bits]);
                filtered_toks.0.clear();
                self.1
                    .tokens(node, TokenSelection::Only(only_mask), &mut filtered_toks);
                let expected: Vec<_> = all_toks
                    .0
                    .iter()
                    .copied()
                    .filter(|tok| tok.kind == bits)
                    .collect();
                assert_eq!(
                    filtered_toks.0, expected,
                    "Only({kind:?}) must match filtering All on `{}`",
                    self.0.src
                );
            }
        }
        let reported = self.1.token_kind_masks().present;
        assert_eq!(
            reported, union_mask,
            "present_token_mask must equal exact union of emitted tokens for `{}`",
            self.0.src
        );
        self.0.mask = reported;
        Ok(())
    }
}

struct ShorthandFieldConsumer(bool);
struct ShorthandFieldWalk<'a, T>(&'a mut ShorthandFieldConsumer, &'a T);

impl<'a, T> From<(&'a mut ShorthandFieldConsumer, &'a T)> for ShorthandFieldWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ShorthandFieldConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ShorthandFieldConsumer {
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
        = ShorthandFieldWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ShorthandFieldWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let spec_kind = syntax_types::kind_bits(Kind::Node(Node::ImportSpecifier));
        let mut kids = NodeList(Vec::new());
        let mut toks = SyntaxTokenList(Vec::new());
        for (node, facts) in adapter_probe_test::collect_nodes(self.1) {
            if facts.kind != spec_kind {
                continue;
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            assert_eq!(kids.0.len(), 2);
            assert_eq!(
                self.1.node(kids.0[0]).field,
                FieldCode::from(Field::Imported)
            );
            assert_eq!(self.1.node(kids.0[1]).field, FieldCode::from(Field::Local));
            assert_eq!(
                self.1.fact(kids.0[0], SyntaxProperty::StaticName)?,
                SyntaxValue::Text("x".into())
            );
            assert_eq!(
                self.1.fact(kids.0[1], SyntaxProperty::StaticName)?,
                SyntaxValue::Text("x".into())
            );
            toks.0.clear();
            self.1.tokens(kids.0[0], TokenSelection::All, &mut toks);
            assert!(
                toks.0.is_empty(),
                "shorthand imported alias must emit zero direct tokens"
            );
            self.1.tokens(kids.0[1], TokenSelection::All, &mut toks);
            assert_eq!(
                toks.0.len(),
                1,
                "shorthand local binding must own the single token"
            );
            self.0.0 = true;
        }
        Ok(())
    }
}

struct MappedConsumer {
    k_decl: Option<KindBits>,
    k_ancs: Vec<KindBits>,
    t_decl: Option<KindBits>,
    m_decl: Option<KindBits>,
}
struct MappedWalk<'a, T>(&'a mut MappedConsumer, &'a T);

impl<'a, T> From<(&'a mut MappedConsumer, &'a T)> for MappedWalk<'a, T> {
    fn from((consumer, tree): (&'a mut MappedConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for MappedConsumer {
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
        = MappedWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for MappedWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
        let type_access = SyntaxValue::BindingAccess(BindingAccess::Type);
        for (node, facts) in adapter_probe_test::collect_nodes(self.1) {
            if facts.kind != ident_kind {
                continue;
            }
            if self.1.fact(node, SyntaxProperty::BindingAccess)? != type_access {
                continue;
            }
            let SyntaxValue::Text(name) = self.1.fact(node, SyntaxProperty::StaticName)? else {
                continue;
            };
            let mut ancs = NodeList(Vec::new());
            let NodeLookup::Found(decl) =
                self.1
                    .semantic_edge_with_ancestors(node, SemanticEdge::Declaration, &mut ancs)
            else {
                panic!("missing declaration for `{name}`");
            };
            let decl_kind = self.1.node(decl).kind;
            let anc_kinds: Vec<_> = ancs.0.iter().map(|&anc| self.1.node(anc).kind).collect();
            match name.as_str() {
                "K" => {
                    self.0.k_decl = Some(decl_kind);
                    self.0.k_ancs = anc_kinds;
                }
                "T" => self.0.t_decl = Some(decl_kind),
                "M" => self.0.m_decl = Some(decl_kind),
                _ => {}
            }
        }
        Ok(())
    }
}

struct ChainConsumer {
    depths: BTreeMap<usize, i64>,
    cycle_absent: usize,
}
struct ChainWalk<'a, T>(&'a mut ChainConsumer, &'a T);

impl<'a, T> From<(&'a mut ChainConsumer, &'a T)> for ChainWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ChainConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ChainConsumer {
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
        = ChainWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ChainWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let call_kind = syntax_types::kind_bits(Kind::Node(Node::CallExpression));
        let mut args = NodeList(Vec::new());
        for (node, facts) in adapter_probe_test::collect_nodes(self.1) {
            if facts.kind != call_kind {
                continue;
            }
            args.0.clear();
            self.1
                .field_children(node, FieldCode::from(Field::Arguments), &mut args);
            let Some(&arg) = args.0.first() else {
                continue;
            };
            let SyntaxValue::Text(name) = self.1.fact(arg, SyntaxProperty::StaticName)? else {
                continue;
            };
            if let Some(num_str) = name.strip_prefix('a')
                && let Ok(idx) = num_str.parse::<usize>()
            {
                let SyntaxValue::Number(depth) = self.1.fact(arg, SyntaxProperty::BindingDepth)?
                else {
                    panic!("expected BindingDepth for a{idx}");
                };
                let status = self.1.fact(arg, SyntaxProperty::PatternStatus)?;
                assert_eq!(status, SyntaxValue::PatternStatus(PatternStatus::Valid));
                assert!(self.0.depths.insert(idx, i64::from(depth)).is_none());
            } else if name.as_str() == "c1" || name.as_str() == "c2" {
                assert_eq!(
                    self.1.fact(arg, SyntaxProperty::BindingDepth)?,
                    SyntaxValue::Absent
                );
                self.0.cycle_absent += 1;
            } else {
                // Other argument names are not part of the chain test.
            }
        }
        Ok(())
    }
}

struct PurityConsumer(Vec<i64>);
struct PurityWalk<'a, T>(&'a mut PurityConsumer, &'a T);

impl<'a, T> From<(&'a mut PurityConsumer, &'a T)> for PurityWalk<'a, T> {
    fn from((consumer, tree): (&'a mut PurityConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for PurityConsumer {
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
        = PurityWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for PurityWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let decl_kind = syntax_types::kind_bits(Kind::Node(Node::VariableDeclarator));
        let mut inits = NodeList(Vec::new());
        for (node, facts) in adapter_probe_test::collect_nodes(self.1) {
            if facts.kind != decl_kind {
                continue;
            }
            inits.0.clear();
            self.1
                .field_children(node, FieldCode::from(Field::Init), &mut inits);
            if let Some(&init) = inits.0.first() {
                let SyntaxValue::Number(val) = self.1.fact(init, SyntaxProperty::ExpressionPure)?
                else {
                    panic!("expected ExpressionPure number");
                };
                self.0.0.push(i64::from(val));
            }
        }
        Ok(())
    }
}

fn assert_round3_token_fixture(file: &str, src: &str, consumer: &DiffTokenConsumer<'_>) {
    if file == "true_tag.tsx" || file == "false_tag.tsx" {
        assert_eq!(
            consumer.mask[syntax_types::kind_bits(Kind::Token(Token::Boolean))],
            Flag::Lowered
        );
        assert_eq!(
            consumer.mask[syntax_types::kind_bits(Kind::Token(Token::JsxIdentifier))],
            Flag::Raised
        );
    }
    if file == "null_tag.tsx" {
        assert_eq!(
            consumer.mask[syntax_types::kind_bits(Kind::Token(Token::Null))],
            Flag::Lowered
        );
        assert_eq!(
            consumer.mask[syntax_types::kind_bits(Kind::Token(Token::JsxIdentifier))],
            Flag::Raised
        );
    }
    if file == "unicode_ident.ts" {
        let ident_tok = syntax_types::kind_bits(Kind::Token(Token::Identifier));
        let hits = consumer
            .tokens
            .iter()
            .filter(|&&(kind, span)| {
                kind == ident_tok
                    && src.get(
                        usize::try_from(u32::from(span.start)).unwrap_or(0)
                            ..usize::try_from(u32::from(span.end)).unwrap_or(0),
                    ) == Some("N\\u{61}N")
            })
            .count();
        assert_eq!(
            hits, 1,
            "N\\u{{61}}N must be emitted once as a single Identifier token"
        );
    }
}

/// Verify R3-P0-06 (JSX `<true />`/`<false />`/`<null />` & unicode escapes) and
/// R2-P0-19 (unique shorthand physical token ownership across imports/exports/objects/destructuring).
fn run_round3_token_masks_and_shorthand() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();

    let fixtures: [(&str, &str); 9] = [
        ("true_tag.tsx", "const element = <true />;"),
        ("false_tag.tsx", "const element = <false />;"),
        ("null_tag.tsx", "const element = <null />;"),
        (
            "jsx_attrs.tsx",
            "const v = <div true=\"1\" false={0} null data-id=\"k\"><a:true /><Obj.null /></div>;",
        ),
        (
            "unicode_ident.ts",
            "let N\\u{61}N: number = 1;\nfunction f(x\\u0062: string) { return x\\u0062; }\nclass C { #\\u{61} = 1; }\n",
        ),
        (
            "shorthand.ts",
            "import { x } from \"m\";\nexport { x };\nconst o = { x };\nconst { z, w = 1 } = o;\n({ z, w = 1 } = o);\n",
        ),
        (
            "import_type.ts",
            "export default ((): import(\"m\", { with: {} }) => ({}));",
        ),
        (
            "import_assert.js",
            "import \"m\" assert { \"type\": \"json\" };",
        ),
        (
            "plain.jsx",
            "export const App = ({ a }) => <section data-x=\"1\">{a}</section>;",
        ),
    ];

    for (file, src) in fixtures {
        let mut consumer = DiffTokenConsumer {
            src,
            mask: EMPTY_KIND_MASK,
            tokens: Vec::new(),
        };
        assert_eq!(
            adapter_probe_test::open_outbound(
                &adapter,
                &mut consumer,
                &mut storage,
                NameText::from(file),
                ByteSlice::from(src.as_bytes()),
            )?,
            SyntaxAcceptance::Accepted
        );
        assert_round3_token_fixture(file, src, &consumer);
    }

    let mut field_consumer = ShorthandFieldConsumer(false);
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut field_consumer,
            &mut storage,
            NameText::from("imp.ts"),
            ByteSlice::from(b"import { x } from \"m\";\n".as_slice()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert!(field_consumer.0);
    Ok("r3_tokens_ok")
}

fn check_mapped_type_declarations() -> Result<(), Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let mapped_src = b"type M<T> = { [K in keyof T]: K };\ntype Use = M<{ a: number }>;\n";
    let mut mapped_consumer = MappedConsumer {
        k_decl: None,
        k_ancs: Vec::new(),
        t_decl: None,
        m_decl: None,
    };
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut mapped_consumer,
            &mut storage,
            NameText::from("mapped.ts"),
            ByteSlice::from(mapped_src.as_slice()),
        )?,
        SyntaxAcceptance::Accepted
    );
    let mapped_kind = syntax_types::kind_bits(Kind::Node(Node::TSMappedType));
    let alias_kind = syntax_types::kind_bits(Kind::Node(Node::TSTypeAliasDeclaration));
    let tp_kind = syntax_types::kind_bits(Kind::Node(Node::TSTypeParameter));
    let prog_kind = syntax_types::kind_bits(Kind::Node(Node::Program));
    assert_eq!(mapped_consumer.k_decl, Some(mapped_kind));
    assert_eq!(mapped_consumer.k_ancs, vec![prog_kind, alias_kind]);
    assert_eq!(mapped_consumer.t_decl, Some(tp_kind));
    assert_eq!(mapped_consumer.m_decl, Some(alias_kind));
    Ok(())
}

fn check_chain_scaling_and_purity() -> Result<(), Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let mut chain_src = String::from("const a0 = /x/;\n");
    for idx in 1..=500_usize {
        writeln!(chain_src, "const a{idx} = a{};", idx - 1).expect("format chain");
    }
    for idx in 0..=500_usize {
        writeln!(chain_src, "use(a{idx});").expect("format use");
    }
    chain_src.push_str("const c1 = c2; const c2 = c1; use(c1); use(c2);\n");

    let mut chain_consumer = ChainConsumer {
        depths: BTreeMap::new(),
        cycle_absent: 0,
    };
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut chain_consumer,
            &mut storage,
            NameText::from("chain.ts"),
            ByteSlice::from(chain_src.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(chain_consumer.depths.len(), 501);
    for idx in 0..=500_usize {
        let expected = i64::try_from(idx + 1).expect("fits i64");
        assert_eq!(chain_consumer.depths.get(&idx), Some(&expected));
    }
    assert_eq!(chain_consumer.cycle_absent, 2);

    let purity_src = b"const p1 = 1 + 2;\nconst p2 = [1, (2 + 3)];\nconst p3 = class { static x = 1; };\nconst o1 = f();\nconst o2 = [1, f()];\nconst o3 = class { static x = f(); };\nconst o4 = delete obj.k;\n";
    let mut purity_consumer = PurityConsumer(Vec::new());
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut purity_consumer,
            &mut storage,
            NameText::from("purity.ts"),
            ByteSlice::from(purity_src.as_slice()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(purity_consumer.0, vec![1, 1, 1, 0, 0, 0, 0]);
    Ok(())
}

/// Verify R2-P0-19 mapped-type declaration owner, R3-P0-09 canonical purity, and R3-P1-03 O(N) chains.
fn run_round3_mapped_purity_and_chains() -> Result<Value, Failure> {
    check_mapped_type_declarations()?;
    check_chain_scaling_and_purity()?;
    Ok("r3_mapped_chain_ok")
}

/// Round 3 token-mask, shorthand, mapped-type, purity, and chain-scaling regression cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("round3_token_masks_and_shorthand_ownership"),
        word: Word::Succeeds,
        input: || run_round3_token_masks_and_shorthand,
        expect: Expect::Value("r3_tokens_ok"),
    },
    Case {
        name: CaseName("round3_mapped_types_purity_and_chain_scaling"),
        word: Word::Succeeds,
        input: || run_round3_mapped_purity_and_chains,
        expect: Expect::Value("r3_mapped_chain_ok"),
    },
];

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| input());
}
