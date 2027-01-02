//! Codex Round 6 adversarial regression tests for `CPython`-exact complex exponentiation (R6.02),
//! intermediate `NaN` preservation, 1 MiB-bit `Vec<u64>` `BigInt` & structured `ConstantEvalOutcome`
//! (R6.03), and pure `LexicalFileServicePort` handling on `RuffLexicalFile` (R6.08).

use super::super::factory;
use super::facts_constant::{self, ConstantEvalOutcome};
use super::facts_constant_encode::EvalFailure;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ruff_python_ast::{AnyNodeRef, Stmt};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk as NoopLex;
use ryo_language::walk::concepts::syntax_tree::schema::{
    MaskAvailability, NodeList, SyntaxTokenList, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, FieldCode, Flag, NameText, Offset, SyntaxAcceptance, SyntaxProperty};
use std::process::Command;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

struct DictConstantCollector {
    keys: Vec<SyntaxValue>,
}

struct DictConstantWalk<'a, T>(&'a mut DictConstantCollector, &'a T);

impl<'a, T> From<(&'a mut DictConstantCollector, &'a T)> for DictConstantWalk<'a, T> {
    fn from((consumer, tree): (&'a mut DictConstantCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for DictConstantCollector {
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
        = DictConstantWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DictConstantWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let dict_kind = syntax_types::kind_bits(Kind::Node(Node::Dict));
        let keys_field = FieldCode::from(Field::Keys);
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            if self.1.node(node).kind == dict_kind {
                kids.0.clear();
                self.1.field_children(node, keys_field, &mut kids);
                for &key in &kids.0 {
                    self.0
                        .keys
                        .push(self.1.fact(key, SyntaxProperty::ConstantKey)?);
                }
                break;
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

fn open_session<P, C>(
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

fn dict_constant_keys(source: &[u8]) -> Vec<SyntaxValue> {
    let nodes = crate::domain::node::factory::new(QuietKit);
    let adapter = factory::new(Settings::latest(), QuietKit, nodes);
    let mut storage = adapter.storage();
    let mut consumer = DictConstantCollector { keys: Vec::new() };
    let status = open_session(&adapter, &mut consumer, &mut storage, "case.py", source)
        .expect("open_tree succeeds");
    assert_eq!(status, SyntaxAcceptance::Accepted);
    consumer.keys
}

fn eval_single_expr_outcome(expr_src: &str) -> ConstantEvalOutcome {
    let parsed = ruff_python_parser::parse_module(expr_src).expect("valid python expr");
    let Some(Stmt::Expr(stmt)) = parsed.syntax().body.first() else {
        panic!("expected expression statement for {expr_src}");
    };
    facts_constant::evaluate_constant_key(AnyNodeRef::from(stmt.value.as_ref()))
}

/// R6.02: `CPython` 3.13.5 exact binary64 parity for complex exponentiation (`1j**0.1j == 0.8546359991532334`,
/// adjacent ULP `0.8546359991532335` !=, signed-zero cases, and non-trivial complex powers).
#[test]
fn codex_round6_complex_pow_cpython_exact_parity() {
    // Exact Codex R6.02 reproducer: `1j**0.1j == 0.8546359991532334` (NOT `...335`).
    let eq_keys = dict_constant_keys(b"d = {1j**0.1j: 1, 0.8546359991532334: 2}\n");
    assert_eq!(eq_keys.len(), 2_usize);
    assert!(matches!(eq_keys.first(), Some(SyntaxValue::Text(_))));
    assert_eq!(eq_keys.first(), eq_keys.get(1));

    let ne_keys = dict_constant_keys(b"e = {1j**0.1j: 1, 0.8546359991532335: 2}\n");
    assert_eq!(ne_keys.len(), 2_usize);
    assert!(matches!(ne_keys.first(), Some(SyntaxValue::Text(_))));
    assert_ne!(ne_keys.first(), ne_keys.get(1));

    // Additional CPython 3.13.5 bit-exact complex powers and signed-zero cases.
    let exact_pairs: &[(&str, &str)] = &[
        ("1j**0.1j", "0.8546359991532334"),
        ("(-1j)**0.1j", "1.1700887874964219"),
        ("(1+1j)**(1+1j)", "0.2739572538301211+0.5837007587586147j"),
        (
            "(2+3j)**(0.5-0.25j)",
            "2.392363368612349+0.4125823251663711j",
        ),
        (
            "(-0.1-0.1j)**(-2.5-1.5j)",
            "-3.201386553939101+2.1914766211967684j",
        ),
        (
            "(-0.1-0.1j)**(-2.5+0.5j)",
            "85.83816816805093-423.25408724297995j",
        ),
        ("(1j)**(-0.0)", "1"),
        ("(-0.0-0.0j)**0", "1"),
        ("(-0.0-0.0j)**1", "0"),
        ("(-1.0-0.0j)**0.5", "6.123233995736766e-17+1j"),
        ("(-1.0+0.0j)**0.5", "6.123233995736766e-17+1j"),
        ("(0j)**(1e999-1e999)", "0"),
    ];
    for &(lhs, rhs) in exact_pairs {
        let src = format!("d = {{{lhs}: 1, {rhs}: 2}}\n");
        let keys = dict_constant_keys(src.as_bytes());
        assert_eq!(keys.len(), 2_usize, "pair {lhs} == {rhs}");
        assert!(
            matches!(keys.first(), Some(SyntaxValue::Text(_))),
            "expected Text key for {lhs}, got {keys:?}"
        );
        assert_eq!(
            keys.first(),
            keys.get(1),
            "CPython parity mismatch for {lhs} == {rhs}: {keys:?}"
        );
    }

    // Adjacent ULP non-duplicates must produce distinct keys.
    let distinct_pairs: &[(&str, &str)] = &[
        ("1j**0.1j", "0.8546359991532335"),
        ("1j**0.1j", "0.8546359991532333"),
        ("(-1j)**0.1j", "1.170088787496422"),
        ("(1+1j)**(1+1j)", "0.27395725383012115+0.5837007587586147j"),
    ];
    for &(lhs, rhs) in distinct_pairs {
        let src = format!("d = {{{lhs}: 1, {rhs}: 2}}\n");
        let keys = dict_constant_keys(src.as_bytes());
        assert_eq!(keys.len(), 2_usize, "distinct pair {lhs} != {rhs}");
        assert_ne!(
            keys.first(),
            keys.get(1),
            "adjacent ULP should stay distinct for {lhs} vs {rhs}"
        );
    }
}

/// R6.03: Intermediate `NaN` preservation, 1 MiB-bit `Vec<u64>` `BigInt` (`2**4096 == 1<<4096`,
/// `2**16384 == 1<<16384`, `3**4096`), and structured `ConstantEvalOutcome` distinctions.
#[test]
fn codex_round6_intermediate_nan_bigint_and_structured_outcomes() {
    for equal_src in [
        b"d = {(1e999-1e999)**0: 1, 1: 2}\n".as_slice(),
        b"d = {1**(1e999-1e999): 1, 1: 2}\n".as_slice(),
        b"d = {1.0**(1e999-1e999): 1, 1.0: 2}\n".as_slice(),
        b"d = {not (1e999-1e999): 1, False: 2}\n".as_slice(),
        b"d = {not (1e999-1e999+0j): 1, False: 2}\n".as_slice(),
        b"d = {not ((1e999-1e999),): 1, False: 2}\n".as_slice(),
        b"d = {((1e999-1e999)+1)**0: 1, 1: 2}\n".as_slice(),
        b"d = {(1e999-1e999+0j)**0: 1, 1: 2}\n".as_slice(),
        b"d = {(1e999-1e999+0j)**0j: 1, 1: 2}\n".as_slice(),
        b"d = {2**4096: 1, 1<<4096: 2}\n".as_slice(),
        b"d = {2**16384: 1, 1<<16384: 2}\n".as_slice(),
        b"d = {2**65536: 1, 1<<65536: 2}\n".as_slice(),
        b"d = {4**8192: 1, 1<<16384: 2}\n".as_slice(),
        b"d = {(-2)**4097: 1, -(1<<4097): 2}\n".as_slice(),
        b"d = {3**4096: 1, (3**2048)*(3**2048): 2}\n".as_slice(),
        b"d = {(2**4096) // (2**2048): 1, 1<<2048: 2}\n".as_slice(),
    ] {
        let keys = dict_constant_keys(equal_src);
        assert_eq!(
            keys.len(),
            2_usize,
            "src={}",
            String::from_utf8_lossy(equal_src)
        );
        assert!(
            matches!(keys.first(), Some(SyntaxValue::Text(_))),
            "expected Value for {}, got {keys:?}",
            String::from_utf8_lossy(equal_src)
        );
        assert_eq!(
            keys.first(),
            keys.get(1),
            "expected equal keys for {}, got {keys:?}",
            String::from_utf8_lossy(equal_src)
        );
    }

    // Explicit structured outcome classification: LimitExceeded != NotConstant != NonEquatableNan != RuntimeError != Unsupported.
    assert_eq!(
        eval_single_expr_outcome("x\n"),
        ConstantEvalOutcome::NoKey(EvalFailure::NotConstant)
    );
    assert_eq!(
        eval_single_expr_outcome("f'{x}'\n"),
        ConstantEvalOutcome::NoKey(EvalFailure::NotConstant)
    );
    assert_eq!(
        eval_single_expr_outcome("1e999 - 1e999\n"),
        ConstantEvalOutcome::NoKey(EvalFailure::NonEquatableNan)
    );
    assert_eq!(
        eval_single_expr_outcome("((1e999 - 1e999),)\n"),
        ConstantEvalOutcome::NoKey(EvalFailure::NonEquatableNan)
    );
    assert_eq!(
        eval_single_expr_outcome("1 / 0\n"),
        ConstantEvalOutcome::NoKey(EvalFailure::RuntimeError)
    );
    assert_eq!(
        eval_single_expr_outcome("2.0 ** 1024\n"),
        ConstantEvalOutcome::NoKey(EvalFailure::RuntimeError)
    );
    assert_eq!(
        eval_single_expr_outcome("(1e300 + 0j) ** 2\n"),
        ConstantEvalOutcome::NoKey(EvalFailure::RuntimeError)
    );
    assert_eq!(
        eval_single_expr_outcome("2 ** 1048576\n"),
        ConstantEvalOutcome::NoKey(EvalFailure::LimitExceeded)
    );
    assert_eq!(
        eval_single_expr_outcome("1 << 1048576\n"),
        ConstantEvalOutcome::NoKey(EvalFailure::LimitExceeded)
    );
    assert_eq!(
        eval_single_expr_outcome("3 ** 65536\n"),
        ConstantEvalOutcome::NoKey(EvalFailure::LimitExceeded)
    );
    assert_eq!(
        eval_single_expr_outcome("1 @ 2\n"),
        ConstantEvalOutcome::NoKey(EvalFailure::Unsupported)
    );
}

struct RejectedLexicalAuditConsumer {
    diagnostics: Vec<ByteSpan>,
    ast_walks: usize,
    lexical_walks: usize,
    tokens: SyntaxTokenList,
    comment_count: usize,
    has_comment_token: Flag,
    masks_supported: bool,
    unsupported_token_fact_refused: bool,
    line_end: Offset,
}

struct RejectedAstWalk<'a>(&'a mut RejectedLexicalAuditConsumer);

impl<'a, T> From<(&'a mut RejectedLexicalAuditConsumer, &'a T)> for RejectedAstWalk<'a> {
    fn from((consumer, _): (&'a mut RejectedLexicalAuditConsumer, &'a T)) -> Self {
        Self(consumer)
    }
}

impl TreeWalkServicePort for RejectedAstWalk<'_> {
    fn run(&mut self) -> Result<(), WalkError> {
        self.0.ast_walks += 1_usize;
        Ok(())
    }
}

struct RejectedLexWalk<'a, L>(&'a mut RejectedLexicalAuditConsumer, &'a L);

impl<'a, L> From<(&'a mut RejectedLexicalAuditConsumer, &'a L)> for RejectedLexWalk<'a, L> {
    fn from((consumer, lexical): (&'a mut RejectedLexicalAuditConsumer, &'a L)) -> Self {
        Self(consumer, lexical)
    }
}

impl TreeConsumerServicePort for RejectedLexicalAuditConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        self.diagnostics.push(span);
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = RejectedAstWalk<'a>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = RejectedLexWalk<'a, L>
    where
        Self: 'a;
}

impl<L: LexicalFileServicePort> TreeWalkServicePort for RejectedLexWalk<'_, L> {
    fn run(&mut self) -> Result<(), WalkError> {
        self.0.lexical_walks += 1_usize;
        self.1.file_tokens(TokenSelection::All, &mut self.0.tokens);
        self.0.comment_count = self.1.comments().len();
        let comment_kind = syntax_types::kind_bits(Kind::Token(Token::Comment));
        self.0.has_comment_token = self.1.has_token_kind(comment_kind);
        let masks = self.1.token_kind_masks();
        self.0.masks_supported = masks.availability == MaskAvailability::Supported
            && masks.present[comment_kind] == Flag::Raised;
        if let Some(&first_tok) = self.0.tokens.0.first() {
            self.0.unsupported_token_fact_refused =
                self.1.token_fact(first_tok, SyntaxProperty::DecorationItem)
                    == Err(WalkError::Unsupported);
        }
        self.0.line_end = self.1.logical_line_end(Offset::from(0_u32));
        Ok(())
    }
}

/// R6.08: Rejected Python input invokes `LexicalWalk` over `RuffLexicalFile` (never a fake AST
/// `Walk`), preserves tokens/comments/masks/diagnostics, and returns `Rejected`.
#[test]
fn codex_round6_rejected_lexical_file_uses_lexical_walk_without_fake_ast() {
    let nodes = crate::domain::node::factory::new(QuietKit);
    let adapter = factory::new(Settings::latest(), QuietKit, nodes);
    let mut storage = adapter.storage();
    let src = b"if True print(1)\n# trailing comment\n";
    let mut consumer = RejectedLexicalAuditConsumer {
        diagnostics: Vec::new(),
        ast_walks: 0_usize,
        lexical_walks: 0_usize,
        tokens: SyntaxTokenList(Vec::new()),
        comment_count: 0_usize,
        has_comment_token: Flag::Lowered,
        masks_supported: false,
        unsupported_token_fact_refused: false,
        line_end: Offset::from(0_u32),
    };
    let status = open_session(&adapter, &mut consumer, &mut storage, "broken.py", src)
        .expect("open_tree returns Rejected cleanly");
    assert_eq!(status, SyntaxAcceptance::Rejected);
    assert!(
        !consumer.diagnostics.is_empty(),
        "syntax diagnostics recorded"
    );
    assert_eq!(consumer.ast_walks, 0_usize);
    assert_eq!(consumer.lexical_walks, 1_usize);
    assert!(!consumer.tokens.0.is_empty(), "real lexed tokens exposed");
    assert_eq!(consumer.comment_count, 1_usize, "real comments exposed");
    assert_eq!(consumer.has_comment_token, Flag::Raised);
    assert!(consumer.masks_supported);
    assert!(consumer.unsupported_token_fact_refused);
    assert!(u32::from(consumer.line_end) > 0_u32);
}

/// R6.02: Live `CPython` 3.13 differential parity matrix (>= 600 finite complex power cases)
/// verifying 100% exact binary64 duplicate detection and adjacent-ULP non-duplicate distinction.
#[test]
fn codex_round6_complex_pow_600_matrix_live_cpython_parity() {
    let py_script = r"
import math
bases = [
    '1j', '-1j', '2j', '-0.5j', '1+1j', '1-1j', '-1+1j', '-1-1j',
    '2+3j', '2-3j', '-2+3j', '-0.1-0.1j', '0.5+0.25j', '-0.5-0.25j',
    '3.5-1.5j', '-3.5+1.5j', '0.25+2j', '1.25-0.75j', '-0.0+1j', '-1.0+0.0j',
]
exps = [
    '0.1j', '-0.1j', '0.5j', '-0.5j', '1j', '-1j', '1.5j', '-1.5j',
    '0.5', '-0.5', '1.5', '-1.5', '2.5', '-2.5', '0.1', '-0.1',
    '1+1j', '1-1j', '-1+1j', '0.5-0.25j', '-0.5+0.25j', '0.25+0.75j',
    '-2.5-1.5j', '-2.5+0.5j', '0.1+0.2j', '-0.3-0.4j', '2+0.5j', '-2-0.5j',
    '0.0', '-0.0', '2', '-2', '3', '-3',
]
for b in bases:
    for e in exps:
        expr = f'({b})**({e})'
        try:
            v = eval(expr)
        except Exception:
            continue
        if not isinstance(v, (complex, float, int)):
            continue
        c = complex(v)
        if not (math.isfinite(c.real) and math.isfinite(c.imag)):
            continue
        if c.imag == 0.0:
            lit = repr(c.real)
            adj = repr(math.nextafter(c.real, math.inf))
        else:
            lit = repr(c)
            adj = repr(complex(math.nextafter(c.real, math.inf), c.imag))
        print(f'{expr}\t{lit}\t{adj}')
";
    let output = Command::new("python3")
        .args(["-c", py_script])
        .output()
        .expect("python3 must be available for live CPython differential parity");
    assert!(
        output.status.success(),
        "python3 parity matrix script failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("valid utf8 from python3");
    let mut checked = 0_usize;
    let mut mismatches = Vec::new();
    for line in stdout.lines() {
        let mut parts = line.split('\t');
        let Some(expr) = parts.next() else { continue };
        let Some(lit) = parts.next() else { continue };
        let Some(adj) = parts.next() else { continue };
        checked += 1_usize;
        let got = eval_single_expr_outcome(expr);
        let expected = eval_single_expr_outcome(lit);
        let adjacent = eval_single_expr_outcome(adj);
        if got != expected || !matches!(got, ConstantEvalOutcome::Value(_)) {
            mismatches.push(format!("{expr}: got={got:?} expected={expected:?} ({lit})"));
        }
        if got == adjacent {
            mismatches.push(format!("{expr}: adjacent ULP collided with {adj}: {got:?}"));
        }
    }
    assert!(
        checked >= 600_usize,
        "expected >= 600 finite complex power cases, checked {checked}"
    );
    assert!(
        mismatches.is_empty(),
        "CPython complex pow parity mismatches ({} / {checked}):\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}
