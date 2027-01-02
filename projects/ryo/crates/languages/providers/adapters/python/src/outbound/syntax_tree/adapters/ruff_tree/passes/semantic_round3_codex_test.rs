//! Codex Round 3 adversarial regression tests for unified numeric ordering & tuple `ExpressionKey`
//! (R3.02), iterative `collect_globals_from_body` (R3.09), O(K + L) distinct qualified
//! `BindingTarget` storage (R3.10), class-body generator `__class__` cell resolution (R3.11),
//! and zero-fallback arena/finalizer handle errors (R3.14).

use super::super::factory;
use super::super::types::{IdentSlice, PACKED_ORIGIN_MAIN, ScopedSpan, SpanKey};
use super::annotations;
use super::binding_target;
use super::binding_target_storage::{BindingTargetBuild, BindingTargetScratch, BindingTargetTable};
use super::dismantle;
use super::semantic::PySemantic;
use super::semantic_arena::{ArenaBuffers, OptIdent, SemanticArena};
use super::semantic_finalize::{self, FinalizeOut, FinalizeScratch, FinalizeTarget};
use super::semantic_types::{
    ArenaBindingKind, ArenaHandleError, OccResolution, QualHeadBloom, QualPrefix, RecordedEntry,
    RecordedOcc, SemanticScratch, SemanticTarget,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::{Settings, TargetVersion};
use ruff_python_ast::{
    AtomicNodeIndex, Expr, ExprBooleanLiteral, Identifier, Mod, ModModule,
    NodeKind as RuffNodeKind, PySourceType, PythonVersion, Stmt, StmtGlobal, StmtIf,
};
use ruff_python_parser::{Mode, ParseOptions};
use ruff_python_semantic::{BindingFlags, BindingId, ScopeId};
use ruff_text_size::{TextRange, TextSize};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk as NoopLex;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeList, SyntaxFactBytesView};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Flag, NameText, Offset, SyntaxAcceptance, SyntaxProperty};
use std::fmt::Write as _;
use std::thread::{self, Builder};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

struct NodePropCollector {
    target_kind: u16,
    property: SyntaxProperty,
    values: Vec<SyntaxValue>,
}

struct NodePropWalk<'a, T>(&'a mut NodePropCollector, &'a T);

impl<'a, T> From<(&'a mut NodePropCollector, &'a T)> for NodePropWalk<'a, T> {
    fn from((consumer, tree): (&'a mut NodePropCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for NodePropCollector {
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
        = NodePropWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for NodePropWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            if u16::from(self.1.node(node).kind) == self.0.target_kind {
                self.0.values.push(self.1.fact(node, self.0.property)?);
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

struct NamePropCollector {
    target: &'static str,
    property: SyntaxProperty,
    values: Vec<SyntaxValue>,
    borrowed: Vec<Option<String>>,
}

struct NamePropWalk<'a, T>(&'a mut NamePropCollector, &'a T);

impl<'a, T> From<(&'a mut NamePropCollector, &'a T)> for NamePropWalk<'a, T> {
    fn from((consumer, tree): (&'a mut NamePropCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for NamePropCollector {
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
        = NamePropWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for NamePropWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let name_kind = syntax_types::kind_bits(Kind::Node(Node::Name));
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            if self.1.node(node).kind == name_kind
                && self.1.fact(node, SyntaxProperty::StaticName)?
                    == SyntaxValue::Text(self.0.target.into())
            {
                self.0.values.push(self.1.fact(node, self.0.property)?);
                let fact_val = self.1.fact_bytes(node, self.0.property)?;
                let inner_val = self.1.fact_bytes(node, SyntaxProperty::StaticName)?;
                assert!(matches!(
                    SyntaxFactBytesView::from(&inner_val),
                    SyntaxFactBytesView::Bytes(b) if !<&[u8]>::from(b).is_empty()
                ));
                let borrowed = match SyntaxFactBytesView::from(&fact_val) {
                    SyntaxFactBytesView::Bytes(bytes) => {
                        Some(String::from_utf8(<&[u8]>::from(bytes).to_vec()).expect("valid utf8"))
                    }
                    SyntaxFactBytesView::Absent => None,
                };
                self.0.borrowed.push(borrowed);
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

fn open_with_settings<C>(
    settings: Settings,
    consumer: &mut C,
    file: &str,
    source: &[u8],
) -> Result<SyntaxAcceptance, WalkError>
where
    C: TreeConsumerServicePort,
{
    let nodes = crate::domain::node::factory::new(QuietKit);
    let adapter = factory::new(settings, QuietKit, nodes);
    let mut storage = adapter.storage();
    open_tree(&adapter, consumer, &mut storage, file, source)
}

fn collect_node_prop(node: Node, property: SyntaxProperty, source: &[u8]) -> Vec<SyntaxValue> {
    let mut consumer = NodePropCollector {
        target_kind: u16::from(syntax_types::kind_bits(Kind::Node(node))),
        property,
        values: Vec::new(),
    };
    let acceptance =
        open_with_settings(Settings::latest(), &mut consumer, "case.py", source).expect("walk ok");
    assert_eq!(acceptance, SyntaxAcceptance::Accepted);
    consumer.values
}

fn collect_name_prop_with(
    settings: Settings,
    target: &'static str,
    property: SyntaxProperty,
    source: &[u8],
) -> (Vec<SyntaxValue>, Vec<Option<String>>) {
    let mut consumer = NamePropCollector {
        target,
        property,
        values: Vec::new(),
        borrowed: Vec::new(),
    };
    let acceptance =
        open_with_settings(settings, &mut consumer, "case.py", source).expect("walk ok");
    assert_eq!(acceptance, SyntaxAcceptance::Accepted);
    (consumer.values, consumer.borrowed)
}

struct ListOrderCollector {
    orders: Vec<String>,
}

struct ListOrderWalk<'a, T>(&'a mut ListOrderCollector, &'a T);

impl<'a, T> From<(&'a mut ListOrderCollector, &'a T)> for ListOrderWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ListOrderCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ListOrderCollector {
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
        = ListOrderWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ListOrderWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let list_kind = syntax_types::kind_bits(Kind::Node(Node::List));
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            if self.1.node(node).kind == list_kind {
                kids.0.clear();
                self.1.children(node, &mut kids);
                for &elt in &kids.0 {
                    let SyntaxValue::Text(text) = self.1.fact(elt, SyntaxProperty::NumericOrder)?
                    else {
                        panic!("expected NumericOrder Text");
                    };
                    self.0.orders.push(text.as_str().to_owned());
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

/// R3.02: Unified numeric order across large integral floats (`|x| >= 2^64`), arbitrary bigints,
/// tuple `ExpressionKey` canonicalization, and non-equivalence of precision-losing `int + int` vs
/// `float + int` arithmetic keys.
#[test]
fn numeric_order_and_tuple_expr_key_cover_codex_round3_counterexamples() {
    // 1. `{-2: 0, -2.0: 1}` and `{18446744073709551616: 0, 18446744073709551616.0: 1}`
    //    and `{-18446744073709551616: 0, -18446744073709551616.0: 1}` unify identically.
    let neg_two = collect_node_prop(
        Node::UnaryOp,
        SyntaxProperty::NumericOrder,
        b"d = {-2: 0, -2.0: 1}\n",
    );
    assert_eq!(neg_two.len(), 2_usize);
    assert_eq!(neg_two.first(), neg_two.get(1));

    let big_pos = collect_node_prop(
        Node::Constant,
        SyntaxProperty::NumericOrder,
        b"d = {18446744073709551616: 0, 18446744073709551616.0: 1}\n",
    );
    // constants: 0=18446744073709551616, 1=0, 2=18446744073709551616.0, 3=1
    assert_eq!(big_pos.first(), big_pos.get(2));

    let big_neg = collect_node_prop(
        Node::UnaryOp,
        SyntaxProperty::NumericOrder,
        b"d = {-18446744073709551616: 0, -18446744073709551616.0: 1}\n",
    );
    assert_eq!(big_neg.len(), 2_usize);
    assert_eq!(big_neg.first(), big_neg.get(1));

    // Exact total order around +/- 2^64, 1e20, 1e308, 10^309, and infinities.
    let ten_309 = format!("1{}", "0".repeat(309_usize));
    let order_src = format!(
        "seq = [-1e9999, -{ten_309}, -1e308, -18446744073709551617, -18446744073709551616.0, -18446744073709551615, -2.0, 0, 18446744073709551615, 18446744073709551616.0, 18446744073709551617, 1e20, 1e308, {ten_309}, 1e9999]\n"
    );
    let mut order_collector = ListOrderCollector { orders: Vec::new() };
    assert_eq!(
        open_with_settings(
            Settings::latest(),
            &mut order_collector,
            "order_big.py",
            order_src.as_bytes()
        )
        .expect("order walk"),
        SyntaxAcceptance::Accepted
    );
    assert_eq!(order_collector.orders.len(), 15_usize);
    for pair in order_collector.orders.windows(2_usize) {
        let [left, right] = pair else {
            continue;
        };
        assert!(left < right, "expected {left:?} < {right:?}");
    }

    // 2. Tuple `ConstantKey` canonicalizes numeric/bool/signed literals inside pure constant tuples,
    //    while `ExpressionKey` stays strictly type-distinct (`(True,) != (1,)`, `(2, 3) != (2.0, 3.0)`).
    for src in [
        b"d = {(2, 3): 1, (2.0, 3.0): 2}\n".as_slice(),
        b"d = {(-2, 18446744073709551616): 1, (-2.0, 18446744073709551616.0): 2}\n".as_slice(),
        b"d = {(-18446744073709551616, 1): 0, (-18446744073709551616, 1.0): 1}\n".as_slice(),
        b"d = {(1, 'x'): 1, (True, 'x'): 2}\n".as_slice(),
        b"d = {((2, 3), 4): 1, ((2.0, 3.0), 4.0): 2}\n".as_slice(),
    ] {
        let const_tuples = collect_node_prop(Node::Tuple, SyntaxProperty::ConstantKey, src);
        assert_eq!(
            const_tuples.first(),
            const_tuples.get(const_tuples.len() / 2_usize),
            "tuple ConstantKeys must match for {}",
            String::from_utf8_lossy(src)
        );
        let expr_tuples = collect_node_prop(Node::Tuple, SyntaxProperty::ExpressionKey, src);
        assert_ne!(
            expr_tuples.first(),
            expr_tuples.get(expr_tuples.len() / 2_usize),
            "tuple ExpressionKeys must stay type-distinct for {}",
            String::from_utf8_lossy(src)
        );
    }
    let scalar_keys = collect_node_prop(
        Node::Constant,
        SyntaxProperty::ExpressionKey,
        b"a = [1, 1.0, True]\n",
    );
    assert_ne!(scalar_keys.first(), scalar_keys.get(1));
    assert_ne!(scalar_keys.first(), scalar_keys.get(2));
    assert_ne!(scalar_keys.get(1), scalar_keys.get(2));

    // 3. `{2 + 9007199254740993: 1, 2.0 + 9007199254740993: 2}` produces distinct `ConstantKey`s
    //    and distinct `ExpressionKey`s.
    let arith_keys = collect_node_prop(
        Node::BinOp,
        SyntaxProperty::ConstantKey,
        b"d = {2 + 9007199254740993: 1, 2.0 + 9007199254740993: 2}\n",
    );
    assert_eq!(arith_keys.len(), 2_usize);
    assert_ne!(arith_keys.first(), arith_keys.get(1));
}

/// R3.09: `collect_globals_from_body` must traverse 4,000-deep nested `if` statements iteratively
/// on a 512 KiB thread stack without overflowing native stack space.
#[test]
fn deep_nested_if_collect_globals_runs_iteratively_on_512kib_stack() {
    const DEPTH: usize = 4_000_usize;
    let empty_range = TextRange::new(TextSize::new(0_u32), TextSize::new(0_u32));
    let mut current_body: Vec<Stmt> = vec![Stmt::Global(StmtGlobal {
        node_index: AtomicNodeIndex::NONE,
        range: empty_range,
        names: vec![Identifier::new("deep_global", empty_range)],
    })];
    for _ in 0_usize..DEPTH {
        let if_stmt = Stmt::If(StmtIf {
            node_index: AtomicNodeIndex::NONE,
            range: empty_range,
            test: Box::new(Expr::BooleanLiteral(ExprBooleanLiteral {
                node_index: AtomicNodeIndex::NONE,
                range: empty_range,
                value: true,
            })),
            body: current_body.into(),
            elif_else_clauses: Vec::new(),
        });
        current_body = vec![if_stmt];
    }
    let module = Mod::Module(ModModule {
        node_index: AtomicNodeIndex::NONE,
        range: empty_range,
        body: current_body.into(),
    });
    let empty_ann = annotations::empty();

    thread::scope(|scope| {
        let handle = Builder::new()
            .name(String::from("py-deep-globals"))
            .stack_size(512_usize * 1_024_usize)
            .spawn_scoped(scope, move || {
                let mut scopes = Vec::new();
                let mut bindings = Vec::new();
                let mut module_prefixes = Vec::new();
                let mut import_prefixes = Vec::new();
                let mut arena = SemanticArena::new(
                    PySourceType::Python,
                    PythonVersion::PY313,
                    ArenaBuffers {
                        scopes: &mut scopes,
                        bindings: &mut bindings,
                        module_prefixes: &mut module_prefixes,
                        import_prefixes: &mut import_prefixes,
                    },
                );
                let Mod::Module(mod_body) = &module else {
                    panic!("expected Mod::Module");
                };
                arena
                    .collect_globals_from_body(&mod_body.body)
                    .expect("4000-deep nested if global collection succeeds on 512 KiB stack");
                assert_eq!(
                    arena
                        .scope_has_global(ScopeId::global(), IdentSlice("deep_global"))
                        .expect("scope_has_global succeeds"),
                    Flag::Raised
                );
                assert_eq!(
                    arena
                        .scope_has_global(ScopeId::global(), IdentSlice("missing_global"))
                        .expect("scope_has_global succeeds"),
                    Flag::Lowered
                );

                let mut scratch = SemanticScratch::new();
                let mut sem = PySemantic::new_empty();
                sem.build_into(
                    &module,
                    PySourceType::Python,
                    PythonVersion::PY313,
                    &empty_ann,
                    &mut scratch,
                )
                .expect("full semantic build succeeds on 4000-deep nested if on 512 KiB stack");

                // R4.06: Dismantle and drop the 4,000-deep AST INSIDE the same 512 KiB stack thread.
                dismantle::dismantle_mod(module);
            })
            .expect("spawn 512 KiB thread");
        handle.join().expect("512 KiB thread completes cleanly");
    });
}

/// R3.10: `import <10KB_module> as m; t0 = m.a0; ...; t499 = m.a499` (500 distinct suffixes)
/// must retain strictly `O(K + L)` bytes in `BindingTargetTable` while rendering full dotted names
/// on demand through both `fact` and reentrant `with_fact_bytes`.
#[test]
fn distinct_qualified_binding_targets_retain_linear_bytes_and_render_on_demand() {
    const MODULE_LEN: usize = 10_000_usize;
    const TARGET_COUNT: usize = 500_usize;

    let long_mod = "q".repeat(MODULE_LEN);
    let mut src = String::with_capacity(MODULE_LEN + TARGET_COUNT * 16_usize + 64_usize);
    writeln!(src, "import {long_mod} as m").expect("write import");
    for idx in 0_usize..TARGET_COUNT {
        writeln!(src, "t{idx} = m.a{idx}").expect("write target assign");
    }
    src.push_str("use = (t0, t250, t499)\n");

    let parsed = ruff_python_parser::parse_unchecked(&src, ParseOptions::from(Mode::Module));
    assert_eq!(parsed.errors(), &[]);
    let empty_ann = annotations::empty();
    let mut scratch = SemanticScratch::new();
    let mut sem = PySemantic::new_empty();
    sem.build_into(
        parsed.syntax(),
        PySourceType::Python,
        PythonVersion::PY313,
        &empty_ann,
        &mut scratch,
    )
    .expect("semantic build succeeds");

    let mut target_scratch = BindingTargetScratch::new();
    let mut target_table = BindingTargetTable::new_empty();
    binding_target::build_lazy_targets_into(
        parsed.syntax(),
        &empty_ann,
        &sem,
        BindingTargetBuild {
            scratch: &mut target_scratch,
            targets: &mut target_table,
        },
    );
    assert_eq!(sem.module_prefixes.len(), 1_usize);
    assert_eq!(target_table.texts.len(), TARGET_COUNT);

    let retained_module_bytes: usize = sem.module_prefixes.iter().map(|part| part.0.len()).sum();
    let retained_tail_bytes: usize = target_table
        .texts
        .iter()
        .map(|entry| entry.tail.len())
        .sum();
    let total_retained = retained_module_bytes + retained_tail_bytes;
    // 10 KB module stored once + 500 short suffixes (~2 KB) << 5 MB (500 * 10 KB).
    assert!(
        retained_tail_bytes < 5_000_usize,
        "expected O(K) tail bytes (< 5 KB), got {retained_tail_bytes}"
    );
    assert!(
        total_retained < 20_000_usize,
        "expected O(K + L) total retained bytes (< 20 KB), got {total_retained}"
    );

    for (var, suffix) in [("t0", "a0"), ("t250", "a250"), ("t499", "a499")] {
        let expected = format!("{long_mod}.{suffix}");
        let (owned, borrowed) = collect_name_prop_with(
            Settings::latest(),
            var,
            SyntaxProperty::BindingTarget,
            src.as_bytes(),
        );
        assert!(owned.contains(&SyntaxValue::Text(expected.as_str().into())));
        assert!(borrowed.contains(&Some(expected)));
    }
}

/// R3.11: Class-body generator expressions resolve `__class__` to `DunderClassCell`
/// (`BindingState::Builtin`, `QualifiedName::Absent`) and leave `import os as __class__` unread,
/// while preserving outermost-iterable class scope and Python 3.12+ PEP 709 comprehension inlining.
#[test]
fn class_body_generator_dunder_class_uses_cell_and_leaves_import_unread() {
    // Exact Codex Round 3 counterexample.
    let gen_src = b"import os as __class__\n\nclass C:\n    g = (__class__ for x in [1])\n";
    let import_reads = collect_node_prop(Node::Alias, SyntaxProperty::BindingValueReads, gen_src);
    assert_eq!(
        import_reads,
        vec![SyntaxValue::Number(0_i64.into())],
        "import os as __class__ must remain unread so F401 fires"
    );
    let (gen_states, _) = collect_name_prop_with(
        Settings::latest(),
        "__class__",
        SyntaxProperty::BindingState,
        gen_src,
    );
    assert_eq!(
        gen_states,
        vec![SyntaxValue::BindingState(BindingState::Builtin)]
    );
    let (gen_quals, _) = collect_name_prop_with(
        Settings::latest(),
        "__class__",
        SyntaxProperty::QualifiedName,
        gen_src,
    );
    assert_eq!(gen_quals, vec![SyntaxValue::Absent]);

    // Outermost iterable of a generator expression runs in enclosing class scope (reads module import).
    let iter_src = b"import os as __class__\nclass C:\n    g = (x for x in [__class__])\n";
    let iter_reads = collect_node_prop(Node::Alias, SyntaxProperty::BindingValueReads, iter_src);
    assert_eq!(iter_reads, vec![SyntaxValue::Number(1_i64.into())]);
    let (iter_quals, _) = collect_name_prop_with(
        Settings::latest(),
        "__class__",
        SyntaxProperty::QualifiedName,
        iter_src,
    );
    assert_eq!(iter_quals, vec![SyntaxValue::Text("os".into())]);

    // Nested generator expression inside class body inherits DunderClassCell and hides class vars.
    let nested_src =
        b"import os as __class__\nclass C:\n    cls_attr = 1\n    g = ((__class__, cls_attr) for x in [1])\n";
    assert_eq!(
        collect_node_prop(Node::Alias, SyntaxProperty::BindingValueReads, nested_src),
        vec![SyntaxValue::Number(0_i64.into())]
    );
    let (cls_states, _) = collect_name_prop_with(
        Settings::latest(),
        "cls_attr",
        SyntaxProperty::BindingState,
        nested_src,
    );
    assert_eq!(
        cls_states,
        vec![
            SyntaxValue::BindingState(BindingState::UniqueDeclaration),
            SyntaxValue::BindingState(BindingState::Unbound),
        ]
    );

    // PEP 709: synchronous list comprehension is inlined on Python 3.12+ (reads module `__class__`)
    // but creates a nested scope with `__class__` cell on Python < 3.12 (e.g. PY310/PY311).
    let list_comp_src = b"import os as __class__\nclass C:\n    lc = [__class__ for x in [1]]\n";
    let (py313_quals, _) = collect_name_prop_with(
        Settings::new(TargetVersion::Py313),
        "__class__",
        SyntaxProperty::QualifiedName,
        list_comp_src,
    );
    assert_eq!(py313_quals, vec![SyntaxValue::Text("os".into())]);
    let (py310_states, _) = collect_name_prop_with(
        Settings::new(TargetVersion::Py310),
        "__class__",
        SyntaxProperty::BindingState,
        list_comp_src,
    );
    assert_eq!(
        py310_states,
        vec![SyntaxValue::BindingState(BindingState::Builtin)]
    );
}

fn finalize_single_occ(
    arena: &SemanticArena<'_, '_>,
    entry: RecordedEntry,
) -> Result<(), ArenaHandleError> {
    let directives = FxHashMap::with_hasher(FxBuildHasher);
    let mut scratch = SemanticScratch::new();
    let mut out_sem = PySemantic::new_empty();
    semantic_finalize::finalize_into(
        arena,
        &[entry],
        &directives,
        &[],
        QualHeadBloom::EMPTY,
        FinalizeTarget {
            scratch: FinalizeScratch {
                targets: &mut scratch.targets,
                chain: &mut scratch.chain,
                decl_bids: &mut scratch.decl_bids,
                deletion_bid: &mut scratch.deletion_bid,
                region_stack: &mut scratch.region_stack,
            },
            out: FinalizeOut {
                scope_depths: &mut out_sem.scope_depths,
                scope_regions: &mut out_sem.scope_regions,
                symbols: &mut out_sem.symbols,
                additional_decls: &mut out_sem.additional_decls,
                site_reads: &mut out_sem.site_reads,
                site_value_reads: &mut out_sem.site_value_reads,
                binding_nodes: &mut out_sem.binding_nodes,
                occurrences_map: &mut out_sem.occurrences,
                qual_head_bloom: &mut out_sem.qual_head_bloom,
            },
        },
    )
}

/// R3.14: Out-of-bounds `ScopeId`/`BindingId` handles and unresolved finalizer bindings must fail
/// loudly with `Err(ArenaHandleError)` instead of silently degrading to `Absent`/`Unbound`.
#[test]
fn semantic_arena_and_finalize_fail_loudly_on_invalid_or_unresolved_handles() {
    let mut scopes = Vec::new();
    let mut bindings = Vec::new();
    let mut module_prefixes = Vec::new();
    let mut import_prefixes = Vec::new();
    let mut arena = SemanticArena::new(
        PySourceType::Python,
        PythonVersion::PY313,
        ArenaBuffers {
            scopes: &mut scopes,
            bindings: &mut bindings,
            module_prefixes: &mut module_prefixes,
            import_prefixes: &mut import_prefixes,
        },
    );
    let bad_scope = ScopeId::from_u32(42_u32);
    let bad_bid = BindingId::from_u32(99_u32);
    assert_eq!(
        arena.scope_get(bad_scope, IdentSlice("x")),
        Err(ArenaHandleError::InvalidScope(bad_scope))
    );
    assert_eq!(
        arena.scope_has_global(bad_scope, IdentSlice("x")),
        Err(ArenaHandleError::InvalidScope(bad_scope))
    );
    assert_eq!(
        arena.scope_add(bad_scope, IdentSlice("x"), bad_bid),
        Err(ArenaHandleError::InvalidScope(bad_scope))
    );
    assert_eq!(
        arena.add_ref_load(bad_bid),
        Err(ArenaHandleError::InvalidBinding(bad_bid))
    );

    let occ_target = SemanticTarget {
        span: ScopedSpan {
            origin: PACKED_ORIGIN_MAIN,
            span: SpanKey {
                start: Offset::from(0_u32),
                end: Offset::from(1_u32),
            },
        },
        kind: RuffNodeKind::ExprName,
    };
    let bad_occ = RecordedEntry {
        target: occ_target,
        occ: RecordedOcc {
            resolution: OccResolution::Binding(bad_bid),
            access: BindingAccess::Read,
            use_site_reads: Flag::Lowered,
            qual_eligible: Flag::Lowered,
        },
    };
    assert_eq!(
        finalize_single_occ(&arena, bad_occ),
        Err(ArenaHandleError::InvalidBinding(bad_bid))
    );

    let orphan_bid = arena
        .push_binding(
            TextRange::new(TextSize::new(0_u32), TextSize::new(1_u32)),
            ArenaBindingKind::Assignment,
            BindingFlags::empty(),
            QualPrefix::NONE,
            OptIdent::None,
            OptIdent::None,
        )
        .expect("push_binding succeeds");
    let orphan_occ = RecordedEntry {
        target: occ_target,
        occ: RecordedOcc {
            resolution: OccResolution::Binding(orphan_bid),
            access: BindingAccess::Read,
            use_site_reads: Flag::Lowered,
            qual_eligible: Flag::Lowered,
        },
    };
    assert_eq!(
        finalize_single_occ(&arena, orphan_occ),
        Err(ArenaHandleError::UnresolvedBinding(orphan_bid))
    );
}
