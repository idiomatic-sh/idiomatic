//! Codex Round 4 adversarial regression tests for strict typed `ExpressionKey` (R4.02),
//! sound `CPython` `ConstantKey` evaluation (R4.03), O(1)-stack 300,000-operator end-to-end
//! lifecycle on an 8 MiB stack (R4.06), and fail-loudly `BindingTarget` text handle lookups (R4.12).

use super::super::factory;
use super::binding_target;
use super::binding_target_storage::{
    BindingTargetTable, ResolvedBindingTarget, TargetTextEntry, TargetTextId,
};
use super::semantic::PySemantic;
use super::semantic_types::{ImportPrefixEntry, ImportPrefixIdx, ModulePrefixId, QualPrefix};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use compact_str::CompactString;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk as NoopLex;
use ryo_language::walk::concepts::syntax_tree::schema::{DiagnosticSpanList, NodeList};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, FieldCode, NameText, SyntaxAcceptance, SyntaxProperty};
use std::thread::{self, Builder};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

struct DictKeyPropCollector {
    property: SyntaxProperty,
    keys: Vec<SyntaxValue>,
}

struct DictKeyPropWalk<'a, T>(&'a mut DictKeyPropCollector, &'a T);

impl<'a, T> From<(&'a mut DictKeyPropCollector, &'a T)> for DictKeyPropWalk<'a, T> {
    fn from((consumer, tree): (&'a mut DictKeyPropCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for DictKeyPropCollector {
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
        = DictKeyPropWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DictKeyPropWalk<'_, T> {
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
                    self.0.keys.push(self.1.fact(key, self.0.property)?);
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

fn dict_keys_prop(property: SyntaxProperty, source: &[u8]) -> Vec<SyntaxValue> {
    let nodes = crate::domain::node::factory::new(QuietKit);
    let adapter = factory::new(Settings::latest(), QuietKit, nodes);
    let mut storage = adapter.storage();
    let mut consumer = DictKeyPropCollector {
        property,
        keys: Vec::new(),
    };
    let status = open_lifecycle(&adapter, &mut consumer, &mut storage, "case.py", source)
        .expect("open_tree succeeds");
    assert_eq!(status, SyntaxAcceptance::Accepted);
    consumer.keys
}

fn assert_dict_keys_constant_equal(src: &[u8]) {
    let keys = dict_keys_prop(SyntaxProperty::ConstantKey, src);
    assert_eq!(
        keys.len(),
        2_usize,
        "expected 2 dict keys for {}",
        String::from_utf8_lossy(src)
    );
    assert!(
        matches!(keys.first(), Some(SyntaxValue::Text(_))),
        "expected Text ConstantKey for {}, got {:?}",
        String::from_utf8_lossy(src),
        keys
    );
    assert_eq!(
        keys.first(),
        keys.get(1),
        "expected equal ConstantKeys for {}",
        String::from_utf8_lossy(src)
    );
}

fn assert_dict_keys_constant_distinct(src: &[u8]) {
    let keys = dict_keys_prop(SyntaxProperty::ConstantKey, src);
    assert_eq!(
        keys.len(),
        2_usize,
        "expected 2 dict keys for {}",
        String::from_utf8_lossy(src)
    );
    assert!(
        matches!(keys.first(), Some(SyntaxValue::Text(_)))
            && matches!(keys.get(1), Some(SyntaxValue::Text(_))),
        "expected both Text ConstantKeys for {}, got {:?}",
        String::from_utf8_lossy(src),
        keys
    );
    assert_ne!(
        keys.first(),
        keys.get(1),
        "expected distinct ConstantKeys for {}",
        String::from_utf8_lossy(src)
    );
}

fn assert_dict_keys_constant_absent(src: &[u8]) {
    let keys = dict_keys_prop(SyntaxProperty::ConstantKey, src);
    assert_eq!(keys.len(), 2_usize);
    assert_eq!(keys.first(), Some(&SyntaxValue::Absent));
    assert_eq!(keys.get(1), Some(&SyntaxValue::Absent));
}

/// R4.02 + R4.03: Strict typed `ExpressionKey` + sound `CPython` `ConstantKey` evaluation covering
/// all Codex Round 4 counterexamples and arithmetic/complex/tuple edge cases.
#[test]
fn strict_expression_key_and_sound_constant_key_cover_codex_round4() {
    // Counterexample 1 (SIM114): `(True,)` vs `(1,)` must have DISTINCT ExpressionKeys.
    let sim114_keys = dict_keys_prop(
        SyntaxProperty::ExpressionKey,
        b"d = {(True,): 1, (1,): 2}\n",
    );
    assert_eq!(sim114_keys.len(), 2_usize);
    assert_ne!(sim114_keys.first(), sim114_keys.get(1));

    // Counterexample 2 (F601): `{(str((True,)),): 1, (str((1,)),): 2}` must be Absent for
    // ConstantKey AND distinct for ExpressionKey (NEVER crossing Call boundaries).
    let call_src = b"d = {(str((True,)),): 1, (str((1,)),): 2}\n";
    assert_dict_keys_constant_absent(call_src);
    let call_expr_keys = dict_keys_prop(SyntaxProperty::ExpressionKey, call_src);
    assert_ne!(call_expr_keys.first(), call_expr_keys.get(1));

    // Counterexample 3 (F601): `{2 + 3: 1, 2.0 + 3: 2}` -> EQUAL ConstantKey.
    assert_dict_keys_constant_equal(b"d = {2 + 3: 1, 2.0 + 3: 2}\n");

    // Counterexample 4 (F601): `{2 + 9007199254740993: 1, 2.0 + 9007199254740993: 2}` -> DISTINCT.
    assert_dict_keys_constant_distinct(
        b"d = {2 + 9007199254740993: 1, 2.0 + 9007199254740993: 2}\n",
    );

    // Counterexample 5 (F601): exact large int vs binary64 float and hex literal.
    assert_dict_keys_constant_equal(b"d = {18446744073709551616: 0, 18446744073709551616.0: 1}\n");
    assert_dict_keys_constant_equal(b"d = {18446744073709551616: 1, 0x10000000000000000: 2}\n");

    // Counterexample 6 (F601): nested tuples + mixed arithmetic.
    assert_dict_keys_constant_equal(b"d = {(2, 3): 1, (2.0, 3.0): 2}\n");
    assert_dict_keys_constant_equal(b"d = {((True,), 2 + 3): 1, ((1,), 2.0 + 3): 2}\n");

    // Additional exact CPython arithmetic, complex, bitwise, and negative floor-div/mod semantics.
    for equal_case in [
        b"d = {False: 1, -0.0: 2}\n".as_slice(),
        b"d = {0: 1, 0j: 2}\n".as_slice(),
        b"d = {1 + 0j: 1, True: 2}\n".as_slice(),
        b"d = {1 + 2j: 1, 1.0 + 2j: 2}\n".as_slice(),
        b"d = {-(1 + 2j): 1, -1 - 2j: 2}\n".as_slice(),
        b"d = {9007199254740993 + 0j: 1, 9007199254740992: 2}\n".as_slice(),
        b"d = {-7 // 2: 1, -4: 2}\n".as_slice(),
        b"d = {-7 % 2: 1, 1: 2}\n".as_slice(),
        b"d = {7 // -2: 1, -4: 2}\n".as_slice(),
        b"d = {7 % -2: 1, -1: 2}\n".as_slice(),
        b"d = {1 / 2: 1, 0.5: 2}\n".as_slice(),
        b"d = {(10 ** 400) / (10 ** 400): 1, 1.0: 2}\n".as_slice(),
        b"d = {~True: 1, -2: 2}\n".as_slice(),
        b"d = {~(-5): 1, 4: 2}\n".as_slice(),
        b"d = {(-3) >> 1: 1, -2: 2}\n".as_slice(),
        b"d = {(-5) & 3: 1, 3: 2}\n".as_slice(),
        b"d = {(-5) | 2: 1, -5: 2}\n".as_slice(),
        b"d = {(-5) ^ 3: 1, -8: 2}\n".as_slice(),
        b"d = {1 << 100: 1, 2 ** 100: 2}\n".as_slice(),
        b"d = {2 ** -1: 1, 0.5: 2}\n".as_slice(),
        b"d = {f'hello': 1, 'he' + 'llo': 2}\n".as_slice(),
        b"d = {b'ab': 1, b'a' + b'b': 2}\n".as_slice(),
    ] {
        assert_dict_keys_constant_equal(equal_case);
    }

    for distinct_case in [
        b"d = {9007199254740993 + 0j: 1, 9007199254740993: 2}\n".as_slice(),
        b"d = {'a': 1, b'a': 2}\n".as_slice(),
        b"d = {('a;b', 'c'): 1, ('a', 'b;c'): 2}\n".as_slice(),
        b"d = {None: 1, ...: 2}\n".as_slice(),
    ] {
        assert_dict_keys_constant_distinct(distinct_case);
    }

    // NaN, ZeroDivisionError, huge exponent DoS guard, and non-constants return Absent.
    for absent_case in [
        b"d = {1e309 - 1e309: 1, 1e309 - 1e309: 2}\n".as_slice(),
        b"d = {1 / 0: 1, 1 // 0: 2}\n".as_slice(),
        b"d = {2 ** 1000000000: 1, 1 << 1048576: 2}\n".as_slice(),
        b"d = {f'{x}': 1, f'{x}': 2}\n".as_slice(),
        b"d = {(name, 1): 1, (name, 1): 2}\n".as_slice(),
    ] {
        assert_dict_keys_constant_absent(absent_case);
    }
}

/// R5.01 + R5.02: Complex exponentiation, negative float fractional exponentiation, IEEE-754
/// infinity/zero `float_pow` edge cases, and bare >2048-bit & >4096-bit cross-radix integer literals.
#[test]
fn codex_round5_constant_key_complex_float_pow_and_huge_literals() {
    // R5.02: Complex exponentiation, negative float fractional pow, IEEE-754 inf/zero float_pow.
    for equal_case in [
        b"d = {1j ** 2: 1, -1: 2}\n".as_slice(),
        b"d = {1j ** 0: 1, 1: 2}\n".as_slice(),
        b"d = {0j ** 0: 1, 1: 2}\n".as_slice(),
        b"d = {0j ** 0j: 1, 1: 2}\n".as_slice(),
        b"d = {0j ** 1: 1, 0: 2}\n".as_slice(),
        b"d = {1j ** 4: 1, 1: 2}\n".as_slice(),
        b"d = {1j ** -1: 1, -1j: 2}\n".as_slice(),
        b"d = {1j ** 100: 1, 1: 2}\n".as_slice(),
        b"d = {1j ** -100: 1, 1: 2}\n".as_slice(),
        b"d = {(1 + 2j) ** 3: 1, -11 - 2j: 2}\n".as_slice(),
        b"d = {(-1) ** 0.5: 1, 6.123233995736766e-17 + 1j: 2}\n".as_slice(),
        b"d = {(-1.0) ** 0.5: 1, 6.123233995736766e-17 + 1j: 2}\n".as_slice(),
        b"d = {(-1.0) ** 1e999: 1, 1: 2}\n".as_slice(),
        b"d = {(-1.0) ** -1e999: 1, 1: 2}\n".as_slice(),
        b"d = {1.0 ** 1e999: 1, 1: 2}\n".as_slice(),
        b"d = {0.0 ** -1e999: 1, 1e999: 2}\n".as_slice(),
        b"d = {(-0.0) ** -1e999: 1, 1e999: 2}\n".as_slice(),
        b"d = {0.0 ** 1e999: 1, 0: 2}\n".as_slice(),
        b"d = {0.0 ** 0.0: 1, 1: 2}\n".as_slice(),
        b"d = {(-1e999) ** 0.5: 1, 1e999: 2}\n".as_slice(),
        b"d = {(-1e999) ** -0.5: 1, 0: 2}\n".as_slice(),
        b"d = {(-1e999) ** 1.0: 1, -1e999: 2}\n".as_slice(),
        b"d = {(-1e999) ** 2.0: 1, 1e999: 2}\n".as_slice(),
        b"d = {(-1e999) ** -1.0: 1, 0: 2}\n".as_slice(),
        b"d = {2 ** 2048: 1, 1 << 2048: 2}\n".as_slice(),
        b"d = {2 ** 4095: 1, 1 << 4095: 2}\n".as_slice(),
        b"d = {2 ** 4096: 1, 1 << 4096: 2}\n".as_slice(),
        b"d = {2 ** 16384: 1, 1 << 16384: 2}\n".as_slice(),
        b"d = {(True,): 1, (1,): 2}\n".as_slice(),
    ] {
        assert_dict_keys_constant_equal(equal_case);
    }

    // R5.01 & R5.02: Non-constants, NaN, ZeroDivisionError, overflow -> Absent.
    for absent_case in [
        b"d = {(object(),): 1, (object(),): 2}\n".as_slice(),
        b"d = {(float('nan'),): 1, (float('nan'),): 2}\n".as_slice(),
        b"d = {((1e999 - 1e999),): 1, ((1e999 - 1e999),): 2}\n".as_slice(),
        b"d = {1e999 - 1e999: 1, 1e999 - 1e999: 2}\n".as_slice(),
        b"d = {0j ** -1: 1, 0j ** -1: 2}\n".as_slice(),
        b"d = {0j ** 1j: 1, 0j ** 1j: 2}\n".as_slice(),
        b"d = {0.0 ** -1.0: 1, 0.0 ** -1.0: 2}\n".as_slice(),
        b"d = {2.0 ** 1024: 1, 2.0 ** 1024: 2}\n".as_slice(),
        b"d = {(1e300 + 0j) ** 2: 1, (1e300 + 0j) ** 2: 2}\n".as_slice(),
        b"d = {2 ** 1048576: 1, 1 << 1048576: 2}\n".as_slice(),
    ] {
        assert_dict_keys_constant_absent(absent_case);
    }

    // R5.02: Bare >2048-bit AND >4096-bit integer literals (hex, oct, bin, decimal, unary +/-).
    let hex_2049 = format!("0x1{}", "0".repeat(512_usize));
    let dec_2049 = concat!(
        "32317006071311007300714876688669951960444102669715484032130345427524655138867890893197201",
        "41152291346368871796092189801949411955915049092109508815238644828312063087736730099609175",
        "01977503896521067960576383840675682767922186426197561618380943384761704705816458520363050",
        "42887575891541065808607552399123930385521914333389668342420684974786564569494856176035326",
        "32205807780565933102619270846031415025859286417711672594360371846185735759835115230164590",
        "44036976132332872312271256847108202097251571017269313234696785425806566979350459972683529",
        "98638215525166389437335543602135433229604645318478604952148193555853611059596230656"
    );
    let hex_2049_repeat = format!("d = {{{hex_2049}: 1, {hex_2049}: 2}}\n");
    let hex_2049_vs_dec = format!("d = {{{hex_2049}: 1, {dec_2049}: 2}}\n");
    let neg_2049_hex_vs_dec = format!("d = {{-{hex_2049}: 1, -{dec_2049}: 2}}\n");
    assert_dict_keys_constant_equal(hex_2049_repeat.as_bytes());
    assert_dict_keys_constant_equal(hex_2049_vs_dec.as_bytes());
    assert_dict_keys_constant_equal(neg_2049_hex_vs_dec.as_bytes());

    let hex_2049_vs_shift = format!("d = {{{hex_2049}: 1, 1 << 2048: 2}}\n");
    assert_dict_keys_constant_equal(hex_2049_vs_shift.as_bytes());

    // 10,001-bit bare literal (`1 << 10000`, far beyond the 4096-bit arithmetic bound):
    // hex (`0x1` + 2500 zeros), binary (`0b1` + 10000 zeros), octal (`0o2` + 3333 zeros, since
    // 10000 = 3 * 3333 + 1), and unary `-` / `+` all normalize to the exact same canonical key!
    let hex_10k = format!("0x1{}", "0".repeat(2500_usize));
    let bin_10k = format!("0b1{}", "0".repeat(10_000_usize));
    let oct_10k = format!("0o2{}", "0".repeat(3333_usize));
    let hex_vs_bin_10k = format!("d = {{{hex_10k}: 1, {bin_10k}: 2}}\n");
    let hex_vs_oct_10k = format!("d = {{{hex_10k}: 1, {oct_10k}: 2}}\n");
    let neg_hex_vs_bin_10k = format!("d = {{-{hex_10k}: 1, -{bin_10k}: 2}}\n");
    let pos_hex_vs_bin_10k = format!("d = {{+{hex_10k}: 1, {bin_10k}: 2}}\n");
    assert_dict_keys_constant_equal(hex_vs_bin_10k.as_bytes());
    assert_dict_keys_constant_equal(hex_vs_oct_10k.as_bytes());
    assert_dict_keys_constant_equal(neg_hex_vs_bin_10k.as_bytes());
    assert_dict_keys_constant_equal(pos_hex_vs_bin_10k.as_bytes());

    // Arithmetic on 10,001-bit literals succeeds under the 1 MiB-bit BigInt representation,
    // while exceeding the 1 MiB-bit bound cleanly returns Absent (EvalFailure::LimitExceeded).
    let huge_arith = format!("d = {{{hex_10k} + 0: 1, {hex_10k}: 2}}\n");
    assert_dict_keys_constant_equal(huge_arith.as_bytes());
    let over_limit = b"d = {2 ** 1048576: 1, 1 << 1048576: 2}\n";
    assert_dict_keys_constant_absent(over_limit);
}

struct FullLifecycleConsumer {
    node_count: usize,
    sem_hits: usize,
    const_key_present: usize,
}

struct FullLifecycleWalk<'a, T>(&'a mut FullLifecycleConsumer, &'a T);

impl<'a, T> From<(&'a mut FullLifecycleConsumer, &'a T)> for FullLifecycleWalk<'a, T> {
    fn from((consumer, tree): (&'a mut FullLifecycleConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for FullLifecycleConsumer {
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
        = FullLifecycleWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for FullLifecycleWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        let mut diags = DiagnosticSpanList(Vec::new());
        self.1.semantic_diagnostics(&mut diags);
        assert_eq!(diags.0, Vec::<ByteSpan>::new());

        let mut stack = vec![root];
        let mut kids = NodeList(Vec::new());
        let assign_kind = syntax_types::kind_bits(Kind::Node(Node::Assign));
        let val_field = FieldCode::from(Field::Value);
        while let Some(node) = stack.pop() {
            self.0.node_count += 1_usize;
            if self.1.node(node).kind == assign_kind {
                let mut rhs = NodeList(Vec::new());
                self.1.field_children(node, val_field, &mut rhs);
                if let Some(&expr) = rhs.0.first()
                    && matches!(
                        self.1.fact(expr, SyntaxProperty::ConstantKey)?,
                        SyntaxValue::Text(_)
                    )
                {
                    self.0.const_key_present += 1_usize;
                }
            }
            if self.0.node_count <= 4_usize
                && !matches!(
                    self.1.fact(node, SyntaxProperty::BindingState)?,
                    SyntaxValue::Absent
                )
            {
                self.0.sem_hits += 1_usize;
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

/// R4.06: Exact Codex Round 4 stack-overflow repro (`"x = " + "1+" * 300_000 + "1"`) must parse,
/// walk, run symtable checks, build semantic tables, evaluate `ConstantKey`, AND drop cleanly
/// inside an 8 MiB constrained-stack thread.
#[test]
fn three_hundred_thousand_add_chain_full_lifecycle_fits_in_8mib_stack() {
    const OPS: usize = 300_000_usize;
    let mut src = String::with_capacity(6_usize + OPS * 2_usize);
    src.push_str("x = ");
    for _ in 0_usize..OPS {
        src.push_str("1+");
    }
    src.push_str("1\n");

    thread::scope(|scope| {
        let handle = Builder::new()
            .name(String::from("py-300k-ops"))
            .stack_size(8_usize * 1_024_usize * 1_024_usize)
            .spawn_scoped(scope, || {
                let nodes = crate::domain::node::factory::new(QuietKit);
                let adapter = factory::new(Settings::latest(), QuietKit, nodes);
                let mut storage = adapter.storage();
                let mut consumer = FullLifecycleConsumer {
                    node_count: 0_usize,
                    sem_hits: 0_usize,
                    const_key_present: 0_usize,
                };
                let status = open_lifecycle(
                    &adapter,
                    &mut consumer,
                    &mut storage,
                    "deep_add.py",
                    src.as_bytes(),
                );
                assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
                assert!(consumer.node_count > OPS);
                assert_eq!(consumer.const_key_present, 1_usize);
            })
            .expect("spawn 8 MiB thread");
        handle
            .join()
            .expect("300k-op lifecycle completed without stack overflow");
    });
}

fn open_lifecycle<P, C>(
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

/// R4.12 / R2.09: Invalid finalized `TargetTextId`, `QualPrefix::Import`, or `ModulePrefixId`
/// handles must fail loudly with `Err(WalkError::Library)` instead of silently returning Absent.
#[test]
fn invalid_binding_target_text_and_prefix_handles_fail_loudly() {
    let empty_targets = BindingTargetTable::new_empty();
    let empty_sem = PySemantic::new_empty();

    // 1. Out-of-bounds TargetTextId.
    let bad_target = ResolvedBindingTarget::Text(TargetTextId(77_u32));
    assert_eq!(
        binding_target::resolved_target_to_fact_bytes(bad_target, &empty_targets, &empty_sem),
        Err(WalkError::Library)
    );
    assert_eq!(
        binding_target::resolved_target_to_syntax_value(bad_target, &empty_targets, &empty_sem),
        Err(WalkError::Library)
    );

    // 2. Out-of-bounds QualPrefix::Import handle inside a valid TargetTextEntry.
    let mut bad_import_targets = BindingTargetTable::new_empty();
    bad_import_targets.texts.push(TargetTextEntry {
        prefix: QualPrefix::import(ImportPrefixIdx(99_u32)),
        tail: CompactString::const_new("attr"),
    });
    let valid_id = ResolvedBindingTarget::Text(TargetTextId(0_u32));
    assert_eq!(
        binding_target::resolved_target_to_fact_bytes(valid_id, &bad_import_targets, &empty_sem),
        Err(WalkError::Library)
    );
    assert_eq!(
        binding_target::resolved_target_to_syntax_value(valid_id, &bad_import_targets, &empty_sem),
        Err(WalkError::Library)
    );

    // 3. Valid ImportPrefixEntry referencing an out-of-bounds ModulePrefixId.
    let mut bad_mod_sem = PySemantic::new_empty();
    bad_mod_sem
        .import_prefixes
        .push(ImportPrefixEntry::Module(ModulePrefixId(55_u32)));
    let mut valid_import_targets = BindingTargetTable::new_empty();
    valid_import_targets.texts.push(TargetTextEntry {
        prefix: QualPrefix::import(ImportPrefixIdx(0_u32)),
        tail: CompactString::const_new("sub"),
    });
    assert_eq!(
        binding_target::resolved_target_to_fact_bytes(
            valid_id,
            &valid_import_targets,
            &bad_mod_sem
        ),
        Err(WalkError::Library)
    );
    assert_eq!(
        binding_target::resolved_target_to_syntax_value(
            valid_id,
            &valid_import_targets,
            &bad_mod_sem
        ),
        Err(WalkError::Library)
    );
}
