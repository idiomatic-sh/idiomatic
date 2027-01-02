//! Adversarial Round 2 regression tests for iterative semantic expression traversal (R2.08),
//! zero-fallback arena handles and unbounded alias chains (R2.09), O(K + L) import and RHS string
//! storage (R2.14), ordinary-method `__class__` cell resolution (R2.22), and unified total-order
//! numeric equality (P0.5).

use super::super::factory;
use super::annotations;
use super::binding_target;
use super::binding_target_storage::{BindingTargetBuild, BindingTargetScratch, BindingTargetTable};
use super::semantic::PySemantic;
use super::semantic_arena::{ArenaBuffers, SemanticArena};
use super::semantic_types::{ArenaHandleError, ImportPrefixEntry, SemanticScratch};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ruff_python_ast::{PySourceType, PythonVersion};
use ruff_python_parser::{Mode, ParseOptions};
use ruff_python_semantic::{BindingId, ScopeId};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingState, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk as NoopLex;
use ryo_language::walk::concepts::syntax_tree::schema::NodeList;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance, SyntaxProperty};
use std::fmt::Write as _;
use std::thread::{self, Builder};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

struct NamePropCollector {
    target: &'static str,
    property: SyntaxProperty,
    values: Vec<SyntaxValue>,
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

fn open_with<C>(consumer: &mut C, file: &str, source: &[u8]) -> Result<SyntaxAcceptance, WalkError>
where
    C: TreeConsumerServicePort,
{
    let nodes = crate::domain::node::factory::new(QuietKit);
    let adapter = factory::new(Settings::latest(), QuietKit, nodes);
    let mut storage = adapter.storage();
    open_tree(&adapter, consumer, &mut storage, file, source)
}

fn collect_name_prop(
    target: &'static str,
    property: SyntaxProperty,
    source: &[u8],
) -> Vec<SyntaxValue> {
    let mut consumer = NamePropCollector {
        target,
        property,
        values: Vec::new(),
    };
    let acceptance = open_with(&mut consumer, "case.py", source).expect("semantic walk succeeds");
    assert_eq!(acceptance, SyntaxAcceptance::Accepted);
    consumer.values
}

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

fn collect_node_prop(node: Node, property: SyntaxProperty, source: &[u8]) -> Vec<SyntaxValue> {
    let mut consumer = NodePropCollector {
        target_kind: u16::from(syntax_types::kind_bits(Kind::Node(node))),
        property,
        values: Vec::new(),
    };
    let acceptance = open_with(&mut consumer, "case.py", source).expect("walk succeeds");
    assert_eq!(acceptance, SyntaxAcceptance::Accepted);
    consumer.values
}

/// R2.08: Semantic analysis on 4,000-deep left-associated additions and 4,000-deep attribute
/// chains must run iteratively without overflowing a 512 KiB thread stack.
#[test]
fn deep_semantic_exprs_run_iteratively_on_512kib_thread_stack() {
    const DEPTH: usize = 4_000_usize;

    let mut add_src = String::with_capacity(DEPTH * 4_usize + 32_usize);
    add_src.push_str("x = 0\ny = x");
    for _ in 0_usize..DEPTH {
        add_src.push_str(" + 1");
    }
    add_src.push('\n');

    let mut attr_src = String::with_capacity(DEPTH * 2_usize + 32_usize);
    attr_src.push_str("import a\nz = a");
    for _ in 0_usize..DEPTH {
        attr_src.push_str(".b");
    }
    attr_src.push('\n');

    let parsed_add =
        ruff_python_parser::parse_unchecked(&add_src, ParseOptions::from(Mode::Module));
    assert_eq!(parsed_add.errors(), &[]);
    let parsed_attr =
        ruff_python_parser::parse_unchecked(&attr_src, ParseOptions::from(Mode::Module));
    assert_eq!(parsed_attr.errors(), &[]);
    let empty_ann = annotations::empty();

    thread::scope(|scope| {
        let handle = Builder::new()
            .name(String::from("py-deep-semantic"))
            .stack_size(512_usize * 1_024_usize)
            .spawn_scoped(scope, || {
                let mut scratch = SemanticScratch::new();
                let mut sem_add = PySemantic::new_empty();
                sem_add
                    .build_into(
                        parsed_add.syntax(),
                        PySourceType::Python,
                        PythonVersion::PY313,
                        &empty_ann,
                        &mut scratch,
                    )
                    .expect("4000-deep left-associated addition succeeds on 512 KiB stack");
                let x_reads: u32 = sem_add.symbols.iter().map(|sym| sym.value_reads.0).sum();
                assert_eq!(x_reads, 1_u32);

                let mut sem_attr = PySemantic::new_empty();
                sem_attr
                    .build_into(
                        parsed_attr.syntax(),
                        PySourceType::Python,
                        PythonVersion::PY313,
                        &empty_ann,
                        &mut scratch,
                    )
                    .expect("4000-deep attribute chain succeeds on 512 KiB stack");
                let a_reads: u32 = sem_attr.symbols.iter().map(|sym| sym.value_reads.0).sum();
                assert_eq!(a_reads, 1_u32);
            })
            .expect("spawn 512 KiB thread");
        handle.join().expect("512 KiB thread completes cleanly");
    });
}

/// R2.09: Invalid arena handles fail loudly (no fabricated fallback binding or module scope),
/// and `BindingTarget` resolves arbitrarily long acyclic chains while terminating on cycles.
#[test]
fn semantic_arena_rejects_invalid_handles_and_binding_target_handles_long_and_cyclic_chains() {
    let mut scopes = Vec::new();
    let mut bindings = Vec::new();
    let mut module_prefixes = Vec::new();
    let mut import_prefixes = Vec::new();
    let arena = SemanticArena::new(
        PySourceType::Python,
        PythonVersion::PY313,
        ArenaBuffers {
            scopes: &mut scopes,
            bindings: &mut bindings,
            module_prefixes: &mut module_prefixes,
            import_prefixes: &mut import_prefixes,
        },
    );
    let bad_binding = BindingId::from_u32(99_u32);
    assert_eq!(
        arena.binding(bad_binding).err(),
        Some(ArenaHandleError::InvalidBinding(bad_binding))
    );
    let bad_scope = ScopeId::from_u32(77_u32);
    assert_eq!(
        arena.scope_kind(bad_scope).err(),
        Some(ArenaHandleError::InvalidScope(bad_scope))
    );

    // 64-hop acyclic alias chain (> old MAX_TARGET_HOPS = 16) must resolve completely.
    let mut chain_src = String::from("from typing import NewType\na0 = NewType('ID', int)\n");
    for idx in 1_usize..=64_usize {
        writeln!(chain_src, "a{idx} = a{}", idx - 1_usize).expect("format alias");
    }
    chain_src.push_str("print(a64)\n");
    let targets = collect_name_prop("a64", SyntaxProperty::BindingTarget, chain_src.as_bytes());
    assert!(targets.contains(&SyntaxValue::Text("typing.NewType".into())));

    // Cyclic alias chains must terminate cleanly without hanging or degrading acyclic chains.
    let cycle_src = b"def f():\n    a = b\n    b = a\n    c = d()\n    d = c\n    return (a, c)\n";
    let cycle_a = collect_name_prop("a", SyntaxProperty::BindingTarget, cycle_src);
    assert!(cycle_a.iter().all(|val| *val == SyntaxValue::Absent));
    let cycle_c = collect_name_prop("c", SyntaxProperty::BindingTarget, cycle_src);
    assert!(cycle_c.contains(&SyntaxValue::Text("d".into())));
}

/// R2.14: `from <10KB_module> import a0, ..., a500` and `x0 = ... = x500 = long.chain`
/// must retain strictly `O(K + L)` string bytes rather than `Theta(K * L)`.
#[test]
fn wide_from_imports_and_chained_assigns_store_linear_bytes() {
    const MODULE_LEN: usize = 10_000_usize;
    const IMPORT_COUNT: usize = 500_usize;

    let long_mod = "m".repeat(MODULE_LEN);
    let mut src = String::with_capacity(MODULE_LEN + IMPORT_COUNT * 12_usize + 64_usize);
    write!(src, "from {long_mod} import ").expect("write header");
    for idx in 0_usize..IMPORT_COUNT {
        if idx > 0_usize {
            src.push_str(", ");
        }
        write!(src, "a{idx}").expect("write alias");
    }
    src.push_str("\n_use = (a0, a250, a499)\n");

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
    .expect("wide from-import semantic build succeeds");

    assert_eq!(sem.module_prefixes.len(), 1_usize);
    let retained_bytes: usize = sem
        .module_prefixes
        .iter()
        .map(|part| part.0.len())
        .sum::<usize>()
        + sem
            .import_prefixes
            .iter()
            .map(|entry| match entry {
                ImportPrefixEntry::Module(_) => 0_usize,
                ImportPrefixEntry::FromMember { member, .. } => member.0.len(),
            })
            .sum::<usize>();
    // 10 KB module stored once + 500 short names (~2 KB) << 5 MB (500 * 10 KB).
    assert!(
        retained_bytes < 25_000_usize,
        "expected O(K + L) import bytes (< 25 KB), got {retained_bytes}"
    );

    let q_first = collect_name_prop("a0", SyntaxProperty::QualifiedName, src.as_bytes());
    let q_last = collect_name_prop("a499", SyntaxProperty::QualifiedName, src.as_bytes());
    assert_eq!(
        q_first,
        vec![SyntaxValue::Text(format!("{long_mod}.a0").into())]
    );
    assert_eq!(
        q_last,
        vec![SyntaxValue::Text(format!("{long_mod}.a499").into())]
    );

    // Chained assignment `t0 = t1 = ... = t499 = long_mod_alias.seg1.seg2...` shares 1 RHS string.
    let mut assign_src = format!("import {long_mod} as m\n");
    for idx in 0_usize..IMPORT_COUNT {
        write!(assign_src, "t{idx} = ").expect("write target");
    }
    assign_src.push_str("m.sub.leaf\nprint(t0, t499)\n");
    let parsed_assign =
        ruff_python_parser::parse_unchecked(&assign_src, ParseOptions::from(Mode::Module));
    assert_eq!(parsed_assign.errors(), &[]);
    let mut sem_assign = PySemantic::new_empty();
    sem_assign
        .build_into(
            parsed_assign.syntax(),
            PySourceType::Python,
            PythonVersion::PY313,
            &empty_ann,
            &mut scratch,
        )
        .expect("chained assignment semantic build succeeds");
    let mut target_scratch = BindingTargetScratch::new();
    let mut target_table = BindingTargetTable::new_empty();
    binding_target::build_lazy_targets_into(
        parsed_assign.syntax(),
        &empty_ann,
        &sem_assign,
        BindingTargetBuild {
            scratch: &mut target_scratch,
            targets: &mut target_table,
        },
    );
    assert_eq!(target_table.texts.len(), 1_usize);
    let retained_target_bytes: usize = target_table
        .texts
        .iter()
        .map(|entry| entry.tail.len())
        .sum();
    assert!(
        retained_target_bytes < 100_usize,
        "expected O(1) tail bytes (< 100 B), got {retained_target_bytes}"
    );
    let expected_target = SyntaxValue::Text(format!("{long_mod}.sub.leaf").into());
    let t0_targets = collect_name_prop("t0", SyntaxProperty::BindingTarget, assign_src.as_bytes());
    let t499_targets =
        collect_name_prop("t499", SyntaxProperty::BindingTarget, assign_src.as_bytes());
    assert!(t0_targets.contains(&expected_target));
    assert!(t499_targets.contains(&expected_target));
}

/// R2.22: Ordinary methods and class-body lambdas resolve `__class__` to the implicit
/// `DunderClassCell` rather than an unrelated top-level `import __class__`, while still keeping
/// ordinary class attributes invisible inside method bodies and defaults in class scope.
#[test]
fn ordinary_method_dunder_class_resolves_to_cell_not_unrelated_import() {
    let src = b"import __class__\nclass C:\n    cls_attr = 1\n    def m(self, default=__class__):\n        return (__class__, cls_attr)\n    lam = lambda: __class__\n";

    let quals = collect_name_prop("__class__", SyntaxProperty::QualifiedName, src);
    // 1) default=__class__ (evaluated in Class scope -> resolves to module `import __class__`)
    // 2) return __class__ inside m (resolves to DunderClassCell -> Absent QualifiedName)
    // 3) lambda: __class__ inside C (resolves to DunderClassCell -> Absent QualifiedName)
    assert_eq!(
        quals,
        vec![
            SyntaxValue::Text("__class__".into()),
            SyntaxValue::Absent,
            SyntaxValue::Absent,
        ]
    );

    let states = collect_name_prop("__class__", SyntaxProperty::BindingState, src);
    assert_eq!(
        states,
        vec![
            SyntaxValue::BindingState(BindingState::UniqueDeclaration),
            SyntaxValue::BindingState(BindingState::Builtin),
            SyntaxValue::BindingState(BindingState::Builtin),
        ]
    );

    // Ordinary method without default reference must leave `import __class__` completely unread.
    let unused_src = b"import __class__\nclass C:\n    def m(self):\n        return __class__\n";
    let import_reads =
        collect_node_prop(Node::Alias, SyntaxProperty::BindingValueReads, unused_src);
    assert_eq!(import_reads, vec![SyntaxValue::Number(0_i64.into())]);
    let method_quals = collect_name_prop("__class__", SyntaxProperty::QualifiedName, unused_src);
    assert_eq!(method_quals, vec![SyntaxValue::Absent]);
    let method_states = collect_name_prop("__class__", SyntaxProperty::BindingState, unused_src);
    assert_eq!(
        method_states,
        vec![SyntaxValue::BindingState(BindingState::Builtin)]
    );

    // Class body attributes must remain invisible inside ordinary methods (class_vars_visible check).
    let cls_attr_states = collect_name_prop("cls_attr", SyntaxProperty::BindingState, src);
    assert_eq!(
        cls_attr_states,
        vec![
            SyntaxValue::BindingState(BindingState::UniqueDeclaration),
            SyntaxValue::BindingState(BindingState::Unbound),
        ]
    );
}

struct ListEltsOrder {
    orders: Vec<String>,
}

struct ListEltsWalk<'a, T>(&'a mut ListEltsOrder, &'a T);

impl<'a, T> From<(&'a mut ListEltsOrder, &'a T)> for ListEltsWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ListEltsOrder, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ListEltsOrder {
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
        = ListEltsWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ListEltsWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let list_kind = syntax_types::kind_bits(Kind::Node(Node::List));
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            if self.1.node(node).kind == list_kind {
                kids.0.clear();
                self.1.children(node, &mut kids);
                for &elt in &kids.0 {
                    match self.1.fact(elt, SyntaxProperty::NumericOrder)? {
                        SyntaxValue::Text(text) => self.0.orders.push(text.as_str().to_owned()),
                        SyntaxValue::Absent
                        | SyntaxValue::Number(_)
                        | SyntaxValue::PatternStatus(_)
                        | SyntaxValue::BindingState(_)
                        | SyntaxValue::BindingAccess(_)
                        | SyntaxValue::Expression(_)
                        | SyntaxValue::FloatOrder { .. }
                        | SyntaxValue::Items(_) => {
                            panic!("expected NumericOrder Text for list element");
                        }
                    }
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

/// P0.5: Unified `NumericOrder` equates mixed int/float/bool values (`-2 == -2.0`, `1000 == 1000.0`)
/// and preserves a single strict lexicographic total order across negative, fractional, integral,
/// subnormal, large, and infinite literals.
#[test]
fn numeric_order_unifies_mixed_int_float_equality_and_total_order() {
    let eq_src =
        b"a = (-2, -2.0, 1000, 1000.0, 0, 0.0, -0.0, False, 1, 1.0, True, -1, -1.0, -True)\n";
    let consts = collect_node_prop(Node::Constant, SyntaxProperty::NumericOrder, eq_src);
    let unaries = collect_node_prop(Node::UnaryOp, SyntaxProperty::NumericOrder, eq_src);

    // unaries: 0=-2, 1=-2.0, 2=-0.0, 3=-1, 4=-1.0, 5=-True
    assert_eq!(unaries.first(), unaries.get(1));
    assert_eq!(unaries.get(3), unaries.get(4));
    assert_eq!(unaries.get(3), unaries.get(5));
    // consts: 0=2, 1=2.0, 2=1000, 3=1000.0, 4=0, 5=0.0, 6=0.0(in -0.0), 7=False, 8=1, 9=1.0, 10=True
    assert_eq!(consts.get(2), consts.get(3));
    assert_eq!(consts.get(4), consts.get(5));
    assert_eq!(consts.get(4), consts.get(7));
    assert_eq!(consts.get(4), unaries.get(2));
    assert_eq!(consts.get(8), consts.get(9));
    assert_eq!(consts.get(8), consts.get(10));

    // Strictly ascending mixed int/float sequence covering infinities, bigints, fractions, and subnormals.
    let order_src = b"seq = [-1e9999, -1e300, -18446744073709551616, -2, -1.5, -1, -0.5, -5e-324, 0, 5e-324, 0.5, 1, 1.5, 86399.99999999999, 86400, 86400.00000000001, 86400.25, 86401, 18446744073709551616, 1e300, 1e9999]\n";

    let mut collector = ListEltsOrder { orders: Vec::new() };
    assert_eq!(
        open_with(&mut collector, "order.py", order_src.as_slice()).expect("order walk"),
        SyntaxAcceptance::Accepted
    );
    assert_eq!(collector.orders.len(), 21_usize);
    for pair in collector.orders.windows(2_usize) {
        let [left, right] = pair else {
            continue;
        };
        assert!(
            left < right,
            "expected strict ascending NumericOrder: {left:?} < {right:?}",
        );
    }
}
