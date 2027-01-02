//! Round 2 adversarial regression tests for Python qualification, semantic targets, and token ordering.

use super::super::factory;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk as NoopLex;
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK, NodeList, NodeLookup, SemanticEdge, SyntaxFactBytesView, SyntaxTokenList,
    TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance, SyntaxProperty};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

fn open_tree<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: &str,
    source: &[u8],
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, TreeSessionContext { consumer, storage }));
    session.open_tree(NameText::from(file), ByteSlice::from(source))
}

fn open_with<C>(consumer: &mut C, file: &str, source: &[u8]) -> Result<SyntaxAcceptance, WalkError>
where
    C: TreeConsumerServicePort,
{
    let nodes = crate::domain::node::factory::new(QuietKit);
    let adapter = factory::new(Settings::latest(), QuietKit, nodes);
    let mut storage = adapter.storage();
    open_tree(&adapter, consumer, &mut storage, file, source)
}

/// Differential consumer checking `fact()` vs `with_fact_bytes()` on every AST node & text property.
#[derive(Default)]
struct DiffFactsConsumer {
    checked: usize,
    qnames: Vec<(String, SyntaxValue)>,
}

struct DiffFactsWalk<'a, T>(&'a mut DiffFactsConsumer, &'a T);

impl<'a, T> From<(&'a mut DiffFactsConsumer, &'a T)> for DiffFactsWalk<'a, T> {
    fn from((consumer, tree): (&'a mut DiffFactsConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for DiffFactsConsumer {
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
        = DiffFactsWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DiffFactsWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        const PROPS: [SyntaxProperty; 9] = [
            SyntaxProperty::StaticName,
            SyntaxProperty::QualifiedName,
            SyntaxProperty::BindingKind,
            SyntaxProperty::StringDecoded,
            SyntaxProperty::StringRaw,
            SyntaxProperty::NumericDigits,
            SyntaxProperty::NumericOrder,
            SyntaxProperty::ExpressionKey,
            SyntaxProperty::BindingTarget,
        ];
        let name_kind = syntax_types::kind_bits(Kind::Node(Node::Name));
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            for prop in PROPS {
                let owned = self.1.fact(node, prop)?;
                let borrowed = self.1.fact_bytes(node, prop)?;
                match (&owned, SyntaxFactBytesView::from(&borrowed)) {
                    (SyntaxValue::Text(text), SyntaxFactBytesView::Bytes(bytes)) => {
                        let bytes_text = String::from_utf8_lossy(<&[u8]>::from(bytes));
                        assert_eq!(
                            text.as_str(),
                            bytes_text.as_ref(),
                            "fact vs fact_bytes mismatch for {prop:?}"
                        );
                    }
                    (SyntaxValue::Text(_), SyntaxFactBytesView::Absent) => {
                        panic!("fact_bytes missed Text value for {prop:?}: {owned:?}");
                    }
                    (_, SyntaxFactBytesView::Bytes(bytes)) => {
                        let bytes_text = String::from_utf8_lossy(<&[u8]>::from(bytes));
                        panic!(
                            "fact_bytes fabricated `{bytes_text}` for non-Text {prop:?}: {owned:?}"
                        );
                    }
                    (_, SyntaxFactBytesView::Absent) => {}
                }
                self.0.checked += 1;
            }
            if self.1.node(node).kind == name_kind {
                let sname = if let SyntaxValue::Text(text) =
                    self.1.fact(node, SyntaxProperty::StaticName)?
                {
                    text.to_string()
                } else {
                    String::new()
                };
                let qname = self.1.fact(node, SyntaxProperty::QualifiedName)?;
                self.0.qnames.push((sname, qname));
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            for &ch in kids.0.iter().rev() {
                stack.push(ch);
            }
        }
        Ok(())
    }
}

/// Verify R2-P0-17: augmented assignment & global/nonlocal writes invalidate import qualification,
/// and `fact()` matches `with_fact_bytes()` identically across every node and property.
pub(super) fn run_qualification_invalidation_and_differential_facts() {
    let aug_src = b"from math import pi\nprint(pi)\npi += 1\nprint(pi)\n";
    let mut aug_consumer = DiffFactsConsumer::default();
    assert_eq!(
        open_with(&mut aug_consumer, "aug_pi.py", aug_src),
        Ok(SyntaxAcceptance::Accepted)
    );
    let pi_qnames: Vec<&SyntaxValue> = aug_consumer
        .qnames
        .iter()
        .filter(|(name, _)| name == "pi")
        .map(|(_, val)| val)
        .collect();
    assert_eq!(
        pi_qnames,
        vec![
            &SyntaxValue::Text("math.pi".into()),
            &SyntaxValue::Absent,
            &SyntaxValue::Absent,
        ],
        "pi += 1 must invalidate math.pi qualification for subsequent reads"
    );

    let dir_src = concat!(
        "from math import pi\n",
        "def global_aug():\n",
        "    global pi\n",
        "    before = pi\n",
        "    pi += 1\n",
        "    return pi\n",
        "def global_assign_nested():\n",
        "    global pi\n",
        "    pi = 1\n",
        "    def inner():\n",
        "        return pi\n",
        "    return (pi, inner())\n",
        "def nonlocal_aug():\n",
        "    from math import e\n",
        "    def inner():\n",
        "        nonlocal e\n",
        "        before = e\n",
        "        e += 1\n",
        "        return e\n",
        "    return inner\n",
        "def del_and_shadow(pi):\n",
        "    x = pi\n",
        "    del x\n",
        "    return pi\n",
    );
    let mut dir_consumer = DiffFactsConsumer::default();
    assert_eq!(
        open_with(&mut dir_consumer, "dir_pi.py", dir_src.as_bytes()),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(dir_consumer.checked > 100);
    let pi_vals: Vec<&SyntaxValue> = dir_consumer
        .qnames
        .iter()
        .filter(|(name, _)| name == "pi")
        .map(|(_, val)| val)
        .collect();
    assert_eq!(
        pi_vals,
        vec![
            &SyntaxValue::Text("math.pi".into()),
            &SyntaxValue::Absent,
            &SyntaxValue::Absent,
            &SyntaxValue::Absent,
            &SyntaxValue::Absent,
            &SyntaxValue::Absent,
            &SyntaxValue::Absent,
            &SyntaxValue::Absent,
        ],
        "global aug-assign, global assign + nested closure, and parameter shadowing must all clear math.pi"
    );
    let e_vals: Vec<&SyntaxValue> = dir_consumer
        .qnames
        .iter()
        .filter(|(name, _)| name == "e")
        .map(|(_, val)| val)
        .collect();
    assert_eq!(
        e_vals,
        vec![
            &SyntaxValue::Text("math.e".into()),
            &SyntaxValue::Absent,
            &SyntaxValue::Absent,
        ],
        "nonlocal aug-assign must invalidate math.e for subsequent reads"
    );
}

/// Consumer testing equal-span declaration lookup, annotation semantic targets, and source-order tokens.
struct LocateAndTokensConsumer<'a> {
    src: &'a str,
    equal_span_ok: bool,
    ann_target_ok: bool,
    ordered_names: Vec<String>,
}

struct LocateAndTokensWalk<'a, 's, T>(&'a mut LocateAndTokensConsumer<'s>, &'a T);

impl<'a, 's, T> From<(&'a mut LocateAndTokensConsumer<'s>, &'a T)>
    for LocateAndTokensWalk<'a, 's, T>
{
    fn from((consumer, tree): (&'a mut LocateAndTokensConsumer<'s>, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl<'s> TreeConsumerServicePort for LocateAndTokensConsumer<'s> {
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
        = LocateAndTokensWalk<'a, 's, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for LocateAndTokensWalk<'_, '_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let fn_kind = syntax_types::kind_bits(Kind::Node(Node::FunctionDef));
        let mod_kind = syntax_types::kind_bits(Kind::Node(Node::Module));
        let name_kind = syntax_types::kind_bits(Kind::Node(Node::Name));
        let str_kind = syntax_types::kind_bits(Kind::Node(Node::Constant));
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            let info = self.1.node(node);
            if info.kind == name_kind {
                let sname = self.1.fact(node, SyntaxProperty::StaticName)?;
                if sname == SyntaxValue::Text("f".into()) {
                    let mut ancs = NodeList(Vec::new());
                    let NodeLookup::Found(decl) = self.1.semantic_edge_with_ancestors(
                        node,
                        SemanticEdge::Declaration,
                        &mut ancs,
                    ) else {
                        panic!("expected FunctionDef declaration for recursive f()");
                    };
                    assert_eq!(self.1.node(decl).kind, fn_kind);
                    assert_eq!(ancs.0.len(), 1);
                    assert_eq!(self.1.node(ancs.0[0]).kind, mod_kind);
                    self.0.equal_span_ok = true;
                }
                if sname == SyntaxValue::Text("a".into()) {
                    let mut ancs = NodeList(Vec::new());
                    let NodeLookup::Found(decl) = self.1.semantic_edge_with_ancestors(
                        node,
                        SemanticEdge::Declaration,
                        &mut ancs,
                    ) else {
                        panic!(
                            "expected comprehension target declaration inside annotation SubAst"
                        );
                    };
                    assert_eq!(self.1.node(decl).kind, name_kind);
                    assert!(
                        ancs.0.iter().any(|&anc| self.1.node(anc).kind == str_kind),
                        "annotation target ancestor chain must include enclosing string literal"
                    );
                    self.0.ann_target_ok = true;
                }
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            for &ch in kids.0.iter().rev() {
                stack.push(ch);
            }
        }
        let name_tok = syntax_types::kind_bits(Kind::Token(Token::Name));
        let mut mask = EMPTY_KIND_MASK;
        mask.extend([name_tok]);
        let mut span_toks = SyntaxTokenList(Vec::new());
        self.1.span_tokens(
            self.1.root(),
            self.1.node(self.1.root()).span,
            TokenSelection::Only(mask),
            &mut span_toks,
        );
        let mut file_toks = SyntaxTokenList(Vec::new());
        self.1
            .file_tokens(TokenSelection::Only(mask), &mut file_toks);
        assert_eq!(
            span_toks, file_toks,
            "span_tokens(root) and file_tokens must agree"
        );
        // Verify CSR mask queries are identical regardless of query history (single vs multi-kind).
        let num_tok = syntax_types::kind_bits(Kind::Token(Token::Number));
        let str_tok = syntax_types::kind_bits(Kind::Token(Token::String));
        let mut multi_mask = EMPTY_KIND_MASK;
        multi_mask.extend([name_tok, num_tok, str_tok]);
        let mut multi_a = SyntaxTokenList(Vec::new());
        let mut multi_b = SyntaxTokenList(Vec::new());
        self.1.span_tokens(
            self.1.root(),
            self.1.node(self.1.root()).span,
            TokenSelection::Only(multi_mask),
            &mut multi_a,
        );
        self.1
            .file_tokens(TokenSelection::Only(multi_mask), &mut multi_b);
        assert_eq!(
            multi_a, multi_b,
            "multi-kind CSR span_tokens must match file_tokens"
        );
        self.0.ordered_names = span_toks
            .0
            .iter()
            .map(|tok| {
                let lo = usize::try_from(u32::from(tok.span.start)).unwrap_or(0);
                let hi = usize::try_from(u32::from(tok.span.end)).unwrap_or(0);
                self.0.src.get(lo..hi).unwrap_or_default().to_owned()
            })
            .collect();
        Ok(())
    }
}

/// Verify R2-P0-18 & R2-P1-01: equal-span module/function disambiguation, annotation semantic targets,
/// canonical source-order annotation tokens, and query-history-independent CSR masks.
pub(super) fn run_locate_annotations_and_token_order() {
    // 1. Equal-span `def f(): return f()` with NO trailing newline!
    let eq_src = "def f(): return f()";
    let mut eq_consumer = LocateAndTokensConsumer {
        src: eq_src,
        equal_span_ok: false,
        ann_target_ok: false,
        ordered_names: Vec::new(),
    };
    assert_eq!(
        open_with(&mut eq_consumer, "eq.py", eq_src.as_bytes()),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(
        eq_consumer.equal_span_ok,
        "must locate StmtFunctionDef instead of ModModule"
    );

    // 2. Annotation semantic target inside `x: "[a for a in items]"`
    let ann_src = "x: \"[a for a in items]\"\n";
    let mut ann_consumer = LocateAndTokensConsumer {
        src: ann_src,
        equal_span_ok: false,
        ann_target_ok: false,
        ordered_names: Vec::new(),
    };
    assert_eq!(
        open_with(&mut ann_consumer, "ann.py", ann_src.as_bytes()),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(
        ann_consumer.ann_target_ok,
        "must locate declaration inside annotation sub-AST"
    );

    // 3. Canonical source order for simple and nested stringized annotations
    let order_src = "x: \"Inner\"\ny = 1\n";
    let mut order_consumer = LocateAndTokensConsumer {
        src: order_src,
        equal_span_ok: false,
        ann_target_ok: false,
        ordered_names: Vec::new(),
    };
    assert_eq!(
        open_with(&mut order_consumer, "order.py", order_src.as_bytes()),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(order_consumer.ordered_names, vec!["x", "Inner", "y"]);

    let nested_src = "x: \"list['Inner']\"\ny = 1\n";
    let mut nested_consumer = LocateAndTokensConsumer {
        src: nested_src,
        equal_span_ok: false,
        ann_target_ok: false,
        ordered_names: Vec::new(),
    };
    assert_eq!(
        open_with(&mut nested_consumer, "nested.py", nested_src.as_bytes()),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        nested_consumer.ordered_names,
        vec!["x", "list", "Inner", "y"]
    );
}
