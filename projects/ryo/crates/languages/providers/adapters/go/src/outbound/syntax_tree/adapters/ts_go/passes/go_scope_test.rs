//! Regression proofs for unified Go scope semantics, import identity, and linear spec-list indexing.

use super::super::super::{
    factory as ts_go_factory, schemas,
    types::{GoNode, QualifiedParts, QualifiedQuery, QualifiedTarget, SourceText},
};
use super::super::qualified;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::fmt::Write as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeList, NodeLookup, SemanticEdge};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, KindBits, NameText, SyntaxAcceptance, SyntaxProperty};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort as _;
use ryo_parser::tree::types::ParserSource;
use ryo_parser_go::Storage;

/// Observed Go AST node facts captured for assertions in scope regression tests.
#[derive(Debug)]
struct ObservedNode {
    kind: KindBits,
    span: ByteSpan,
    static_name: Option<String>,
    qualified_name: Option<String>,
    access: Option<BindingAccess>,
    reads: Option<i64>,
    writes: Option<i64>,
    decl_kind: Option<KindBits>,
    shadowed_kind: Option<KindBits>,
}

#[derive(Default)]
struct ScopeAuditConsumer {
    nodes: Vec<ObservedNode>,
}

struct ScopeAuditWalk<'a, T>(&'a mut ScopeAuditConsumer, &'a T);

impl<'a, T> From<(&'a mut ScopeAuditConsumer, &'a T)> for ScopeAuditWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ScopeAuditConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ScopeAuditConsumer {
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
        = ScopeAuditWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

fn read_text_fact<T>(
    tree: &T,
    node: T::Node,
    property: SyntaxProperty,
) -> Result<Option<String>, WalkError>
where
    T: SyntaxTreeServicePort,
{
    match tree.fact(node, property)? {
        SyntaxValue::Text(text) => Ok(Some(text.to_string())),
        SyntaxValue::Absent => Ok(None),
        SyntaxValue::Number(_)
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::BindingState(_)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. }
        | SyntaxValue::Items(_) => panic!("unexpected text fact variant"),
    }
}

fn read_number_fact<T>(
    tree: &T,
    node: T::Node,
    property: SyntaxProperty,
) -> Result<Option<i64>, WalkError>
where
    T: SyntaxTreeServicePort,
{
    match tree.fact(node, property)? {
        SyntaxValue::Number(val) => Ok(Some(i64::from(val))),
        SyntaxValue::Absent => Ok(None),
        SyntaxValue::Text(_)
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::BindingState(_)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. }
        | SyntaxValue::Items(_) => panic!("unexpected numeric fact variant"),
    }
}

fn observe_node<T>(
    tree: &T,
    node: T::Node,
    kind: KindBits,
    span: ByteSpan,
    ancestors: &mut Vec<T::Node>,
) -> Result<ObservedNode, WalkError>
where
    T: SyntaxTreeServicePort,
{
    let static_name = read_text_fact(tree, node, SyntaxProperty::StaticName)?;
    let qualified_name = read_text_fact(tree, node, SyntaxProperty::QualifiedName)?;
    let access = match tree.fact(node, SyntaxProperty::BindingAccess)? {
        SyntaxValue::BindingAccess(acc) => Some(acc),
        SyntaxValue::Absent => None,
        SyntaxValue::Text(_)
        | SyntaxValue::Number(_)
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::BindingState(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. }
        | SyntaxValue::Items(_) => panic!("unexpected BindingAccess variant"),
    };
    let reads = read_number_fact(tree, node, SyntaxProperty::BindingReads)?;
    let writes = read_number_fact(tree, node, SyntaxProperty::BindingWrites)?;
    ancestors.clear();
    let decl_kind = match tree.semantic_edge(node, SemanticEdge::Declaration) {
        NodeLookup::Found(target) => Some(tree.node_kind(target)),
        NodeLookup::Absent => None,
    };
    ancestors.clear();
    let shadowed_kind = match tree.semantic_edge(node, SemanticEdge::Shadowed) {
        NodeLookup::Found(target) => Some(tree.node_kind(target)),
        NodeLookup::Absent => None,
    };
    Ok(ObservedNode {
        kind,
        span,
        static_name,
        qualified_name,
        access,
        reads,
        writes,
        decl_kind,
        shadowed_kind,
    })
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ScopeAuditWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
        let type_ident_kind = syntax_types::kind_bits(Kind::Node(Node::TypeIdentifier));
        let pkg_ident_kind = syntax_types::kind_bits(Kind::Node(Node::PackageIdentifier));
        let selector_kind = syntax_types::kind_bits(Kind::Node(Node::SelectorExpression));
        let qual_type_kind = syntax_types::kind_bits(Kind::Node(Node::QualifiedType));

        let mut stack = vec![self.1.root()];
        let mut children = NodeList(Vec::new());
        let mut ancestors = Vec::new();
        while let Some(node) = stack.pop() {
            let facts = self.1.node(node);
            if facts.kind == ident_kind
                || facts.kind == type_ident_kind
                || facts.kind == pkg_ident_kind
                || facts.kind == selector_kind
                || facts.kind == qual_type_kind
            {
                self.0.nodes.push(observe_node(
                    self.1,
                    node,
                    facts.kind,
                    facts.span,
                    &mut ancestors,
                )?);
            }
            children.0.clear();
            self.1.children(node, &mut children);
            for child in children.0.iter().rev().copied() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

fn audit_go(source: &str) -> Vec<ObservedNode> {
    let adapter = ts_go_factory::new(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = ScopeAuditConsumer::default();
    let status = open_go(&adapter, &mut consumer, &mut storage, source.as_bytes());
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    consumer.nodes
}

fn open_go<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    source: &[u8],
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, TreeSessionContext { consumer, storage }));
    session.open_tree(NameText::from("scope.go"), ByteSlice::from(source))
}

#[test]
fn parameter_names_do_not_shadow_imports_inside_parameter_or_result_lists() {
    let src = concat!(
        "package p\n\n",
        "import \"time\"\n\n",
        "func f(time int, t time.Time) (r time.Time) {\n",
        "    _ = time.Now()\n",
        "    return r\n",
        "}\n",
    );
    let nodes = audit_go(src);
    let qual_type_kind = syntax_types::kind_bits(Kind::Node(Node::QualifiedType));
    let selector_kind = syntax_types::kind_bits(Kind::Node(Node::SelectorExpression));
    let pkg_ident_kind = syntax_types::kind_bits(Kind::Node(Node::PackageIdentifier));
    let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
    let import_spec_kind = syntax_types::kind_bits(Kind::Node(Node::ImportSpec));
    let param_decl_kind = syntax_types::kind_bits(Kind::Node(Node::ParameterDeclaration));

    // Both `t time.Time` and `(r time.Time)` resolve to package `time`.
    let qual_types: Vec<&ObservedNode> = nodes
        .iter()
        .filter(|item| item.kind == qual_type_kind)
        .collect();
    assert_eq!(qual_types.len(), 2_usize);
    for qtype in qual_types {
        assert_eq!(qtype.qualified_name.as_deref(), Some("time.Time"));
    }

    // Both `time` package identifiers in the signature bind to `import "time"`, not parameter `time`.
    let pkg_refs: Vec<&ObservedNode> = nodes
        .iter()
        .filter(|item| item.kind == pkg_ident_kind && item.static_name.as_deref() == Some("time"))
        .collect();
    assert_eq!(pkg_refs.len(), 2_usize);
    for pkg_ref in pkg_refs {
        assert_eq!(pkg_ref.access, Some(BindingAccess::Read));
        assert_eq!(pkg_ref.decl_kind, Some(import_spec_kind));
    }

    // Inside the function body, `time.Now()` IS shadowed by parameter `time`.
    let body_selector = nodes
        .iter()
        .find(|item| item.kind == selector_kind)
        .expect("time.Now selector present");
    assert_eq!(body_selector.qualified_name, None);

    let body_time_pos = src.find("time.Now").expect("body time.Now offset");
    let body_time = nodes
        .iter()
        .find(|item| {
            item.kind == ident_kind
                && usize::try_from(u32::from(item.span.start)) == Ok(body_time_pos)
        })
        .expect("body time identifier present");
    assert_eq!(body_time.access, Some(BindingAccess::Read));
    assert_eq!(body_time.decl_kind, Some(param_decl_kind));
}

#[test]
fn function_body_shares_parameter_scope_for_short_var_reassignment() {
    let src = concat!(
        "package p\n\n",
        "func f(x int) {\n",
        "    x, y := 1, 2\n",
        "    _, _ = x, y\n",
        "    {\n",
        "        x, z := 3, 4\n",
        "        _, _ = x, z\n",
        "    }\n",
        "}\n",
    );
    let nodes = audit_go(src);
    let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
    let param_decl_kind = syntax_types::kind_bits(Kind::Node(Node::ParameterDeclaration));
    let short_var_kind = syntax_types::kind_bits(Kind::Node(Node::ShortVarDeclaration));

    // Parameter `x` is reassigned once (`x, y := 1, 2`) and read once (`_, _ = x, y`).
    let param_x_pos = src.find("x int").expect("param x offset");
    let param_x = nodes
        .iter()
        .find(|item| {
            item.kind == ident_kind
                && usize::try_from(u32::from(item.span.start)) == Ok(param_x_pos)
        })
        .expect("param x present");
    assert_eq!(param_x.access, Some(BindingAccess::Declaration));
    assert_eq!(param_x.writes, Some(1_i64));
    assert_eq!(param_x.reads, Some(1_i64));

    // `x` in `x, y := 1, 2` is a Write to parameter `x`, NOT a new declaration.
    let reassign_x_pos = src.find("x, y := 1, 2").expect("short var offset");
    let reassign_x = nodes
        .iter()
        .find(|item| {
            item.kind == ident_kind
                && usize::try_from(u32::from(item.span.start)) == Ok(reassign_x_pos)
        })
        .expect("short-var x present");
    assert_eq!(reassign_x.access, Some(BindingAccess::Write));
    assert_eq!(reassign_x.decl_kind, Some(param_decl_kind));

    // `y` in `x, y := 1, 2` IS a newly declared variable.
    let decl_y_pos = reassign_x_pos + 3_usize;
    let decl_y = nodes
        .iter()
        .find(|item| {
            item.kind == ident_kind && usize::try_from(u32::from(item.span.start)) == Ok(decl_y_pos)
        })
        .expect("short-var y present");
    assert_eq!(decl_y.access, Some(BindingAccess::Declaration));
    assert_eq!(decl_y.reads, Some(1_i64));

    // In the inner block `{ x, z := 3, 4; ... }`, `x` DOES open a new shadowing declaration.
    let inner_x_pos = src.find("x, z := 3, 4").expect("inner block offset");
    let inner_x = nodes
        .iter()
        .find(|item| {
            item.kind == ident_kind
                && usize::try_from(u32::from(item.span.start)) == Ok(inner_x_pos)
        })
        .expect("inner x present");
    assert_eq!(inner_x.access, Some(BindingAccess::Declaration));
    assert_eq!(inner_x.shadowed_kind, Some(param_decl_kind));

    // Inner read of `x` resolves to the inner short-var declaration, not the parameter.
    let inner_read_x_pos = src.find("_, _ = x, z").expect("inner read offset") + 7_usize;
    let inner_read_x = nodes
        .iter()
        .find(|item| {
            item.kind == ident_kind
                && usize::try_from(u32::from(item.span.start)) == Ok(inner_read_x_pos)
        })
        .expect("inner read x present");
    assert_eq!(inner_read_x.access, Some(BindingAccess::Read));
    assert_eq!(inner_read_x.decl_kind, Some(short_var_kind));
}

#[test]
fn versioned_and_aliased_imports_agree_between_qualified_and_bindings() {
    let src = concat!(
        "package p\n\n",
        "import (\n",
        "    \"example.com/foo/v2\"\n",
        "    \"k8s.io/api/core/v1\"\n",
        "    alias \"example.com/bar/v10\"\n",
        ")\n\n",
        "func f() {\n",
        "    _ = foo.Run()\n",
        "    _ = v1.Pod()\n",
        "    _ = alias.Call()\n",
        "}\n",
    );
    let nodes = audit_go(src);
    let selector_kind = syntax_types::kind_bits(Kind::Node(Node::SelectorExpression));
    let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
    let import_spec_kind = syntax_types::kind_bits(Kind::Node(Node::ImportSpec));

    let qualified_names: Vec<&str> = nodes
        .iter()
        .filter(|item| item.kind == selector_kind)
        .filter_map(|item| item.qualified_name.as_deref())
        .collect();
    assert_eq!(
        qualified_names,
        vec![
            "example.com/foo/v2.Run",
            "k8s.io/api/core/v1.Pod",
            "example.com/bar/v10.Call",
        ]
    );

    for name in ["foo", "v1", "alias"] {
        let ident = nodes
            .iter()
            .find(|item| {
                item.kind == ident_kind
                    && item.static_name.as_deref() == Some(name)
                    && item.access == Some(BindingAccess::Read)
            })
            .unwrap_or_else(|| panic!("expected binding read for imported package {name}"));
        assert_eq!(
            ident.decl_kind,
            Some(import_spec_kind),
            "package {name} must resolve to its ImportSpec in bindings pass"
        );
    }
}

/// Build a grouped `var (...)` declaration inside a function with `count` specs and mid-group shadowing.
fn measure_grouped_var_scans(count: usize) -> (usize, usize, usize) {
    let mid = count / 2_usize;
    let mut src = String::with_capacity(count * 24_usize + 128_usize);
    src.push_str("package p\n\nimport \"example.com/pkg\"\n\nfunc f() {\n    var (\n");
    for idx in 0_usize..count {
        if idx == mid {
            src.push_str("        pkg = pkg.F()\n");
        } else {
            writeln!(src, "        a{idx} = pkg.F()").expect("write var spec");
        }
    }
    src.push_str("    )\n    _ = pkg\n}\n");

    let mut parser_storage = Storage::empty();
    let summary = {
        let parsed = parser_storage
            .parse(ParserSource::from(src.as_str()))
            .expect("parse grouped var");
        TestFlatTreeValidator
            .validate_flat_tree(parsed.tree, ParserSource::from(src.as_str()))
            .expect("valid Go tree");
        parsed.extra
    };
    let token_kinds = schemas::build_token_mask(summary);
    assert_eq!(
        token_kinds[syntax_types::kind_bits(Kind::Token(crate::domain::tokens::types::Token::Var))],
        ryo_language::Flag::Raised
    );

    let flat_tree = parser_storage.tree().expect("valid flat tree");
    let nodes = flat_tree.nodes;
    let parents = parser_storage.parents();
    let operators = parser_storage.operators();
    let state = qualified::collect_file_imports(nodes, SourceText(&src));
    let mut resolved_count = 0_usize;
    let mut shadowed_count = 0_usize;
    for idx in 0_usize..nodes.len() {
        let node = GoNode(u32::try_from(idx).expect("idx fits u32"));
        if let QualifiedParts::Parts { pkg, member } =
            qualified::extract_parts(nodes, node, SourceText(&src))
        {
            match qualified::resolve_qualified(
                &state,
                QualifiedQuery {
                    nodes,
                    parents,
                    operators,
                    node,
                    pkg,
                    member,
                    source: SourceText(&src),
                },
            ) {
                QualifiedTarget::Found {
                    import_path,
                    member: found_member,
                } => {
                    assert_eq!(import_path.0.as_ref(), "example.com/pkg");
                    assert_eq!(found_member.0, "F");
                    resolved_count += 1_usize;
                }
                QualifiedTarget::Absent => {
                    shadowed_count += 1_usize;
                }
            }
        }
    }
    (state.scanned_items.get().0, resolved_count, shadowed_count)
}

#[test]
fn grouped_var_spec_qualification_scales_linearly_not_quadratically() {
    let (scans_64, resolved_64, shadowed_64) = measure_grouped_var_scans(64_usize);
    // Specs 0..=32 (including `pkg = pkg.F()`'s own RHS!) resolve; specs 33..64 are shadowed.
    assert_eq!(resolved_64, 33_usize);
    assert_eq!(shadowed_64, 31_usize);
    assert!(
        scans_64 <= 128_usize,
        "expected O(N) scans for 64 specs, got {scans_64}"
    );

    let (scans_256, resolved_256, shadowed_256) = measure_grouped_var_scans(256_usize);
    assert_eq!(resolved_256, 129_usize);
    assert_eq!(shadowed_256, 127_usize);
    assert!(
        scans_256 <= 512_usize,
        "expected O(N) scans for 256 specs, got {scans_256}"
    );
    assert!(
        scans_256 <= scans_64 * 5_usize,
        "4x larger var group must scale linearly: 64 -> {scans_64}, 256 -> {scans_256}"
    );
}

#[test]
fn local_recursive_type_spec_is_visible_inside_its_own_body_and_shadows_import() {
    let src = concat!(
        "package p\n\n",
        "import T \"example.com/pkg\"\n\n",
        "func f() {\n",
        "    type (\n",
        "        before T.Item\n",
        "        T struct {\n",
        "            next *T\n",
        "            shadowed T.Item\n",
        "        }\n",
        "    )\n",
        "    var _ T\n",
        "    var _ before\n",
        "}\n",
    );
    let nodes = audit_go(src);
    let type_ident_kind = syntax_types::kind_bits(Kind::Node(Node::TypeIdentifier));
    let type_spec_kind = syntax_types::kind_bits(Kind::Node(Node::TypeSpec));
    let qual_type_kind = syntax_types::kind_bits(Kind::Node(Node::QualifiedType));

    // Local `type T` declaration has 2 type uses (`*T` inside its own body + `var _ T`)
    // plus 1 read from the shadowed `T.Item` inside its own body.
    let decl_t_pos = src.find("T struct").expect("type T decl offset");
    let decl_t = nodes
        .iter()
        .find(|item| {
            item.kind == type_ident_kind
                && usize::try_from(u32::from(item.span.start)) == Ok(decl_t_pos)
        })
        .expect("local type T declaration present");
    assert_eq!(decl_t.access, Some(BindingAccess::Declaration));
    assert!(
        decl_t.reads.unwrap_or(0_i64) >= 2_i64,
        "recursive local type T must count self-reference *T and var _ T"
    );

    // Recursive `*T` inside `type T struct { next *T }` resolves to local `TypeSpec`, not import `T`.
    let self_t_pos = src.find("*T").expect("recursive *T offset") + 1_usize;
    let self_t = nodes
        .iter()
        .find(|item| {
            item.kind == type_ident_kind
                && usize::try_from(u32::from(item.span.start)) == Ok(self_t_pos)
        })
        .expect("recursive *T type identifier present");
    assert_eq!(self_t.access, Some(BindingAccess::Type));
    assert_eq!(self_t.decl_kind, Some(type_spec_kind));

    // Following `var _ T` also resolves to local `TypeSpec`.
    let var_t_pos = src.find("var _ T").expect("var _ T offset") + 6_usize;
    let var_t = nodes
        .iter()
        .find(|item| {
            item.kind == type_ident_kind
                && usize::try_from(u32::from(item.span.start)) == Ok(var_t_pos)
        })
        .expect("var _ T type identifier present");
    assert_eq!(var_t.access, Some(BindingAccess::Type));
    assert_eq!(var_t.decl_kind, Some(type_spec_kind));

    // Earlier sibling `before T.Item` resolves to imported package `example.com/pkg.Item`,
    // whereas `shadowed T.Item` inside `T`'s own body is shadowed by local `type T`.
    let qual_types: Vec<&ObservedNode> = nodes
        .iter()
        .filter(|item| item.kind == qual_type_kind)
        .collect();
    assert_eq!(qual_types.len(), 2_usize);
    assert_eq!(
        qual_types[0].qualified_name.as_deref(),
        Some("example.com/pkg.Item"),
        "spec preceding `type T` must still see imported package T"
    );
    assert_eq!(
        qual_types[1].qualified_name, None,
        "local `type T` must shadow imported package T inside its own body"
    );
}

struct ReuseConsumer {
    verified: usize,
}

struct ReuseWalk<'a, T>(&'a mut ReuseConsumer, &'a T);

impl<'a, T> From<(&'a mut ReuseConsumer, &'a T)> for ReuseWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ReuseConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ReuseConsumer {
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
        = ReuseWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ReuseWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
        let mut stack = vec![self.1.root()];
        let mut children = NodeList(Vec::new());
        let mut saw_init_alt = false;
        let mut saw_builtin = false;
        let mut saw_unbound = false;
        let mut saw_shadow = false;
        let mut saw_scope = false;
        while let Some(node) = stack.pop() {
            let facts = self.1.node(node);
            if facts.kind == ident_kind {
                let name = read_text_fact(self.1, node, SyntaxProperty::StaticName)?;
                let state = self.1.fact(node, SyntaxProperty::BindingState)?;
                let scope = read_number_fact(self.1, node, SyntaxProperty::ScopeId)?;
                if scope.is_some_and(|id| id > 0_i64) {
                    saw_scope = true;
                }
                if name.as_deref() == Some("init")
                    && state == SyntaxValue::BindingState(BindingState::AlternativeDeclarations)
                    && let SyntaxValue::Items(items) =
                        self.1.fact(node, SyntaxProperty::BindingDeclaration)?
                {
                    assert_eq!(items.len(), 2_usize);
                    assert!(matches!(
                        items.first(),
                        Some(SyntaxItem {
                            key: SyntaxItemKey::Text(tag),
                            ..
                        }) if tag.as_ref() == "primary"
                    ));
                    assert!(matches!(
                        items.get(1_usize),
                        Some(SyntaxItem {
                            key: SyntaxItemKey::Text(tag),
                            ..
                        }) if tag.as_ref() == "additional"
                    ));
                    saw_init_alt = true;
                }
                if name.as_deref() == Some("len")
                    && state == SyntaxValue::BindingState(BindingState::Builtin)
                {
                    saw_builtin = true;
                }
                if name.as_deref() == Some("externalSym")
                    && state == SyntaxValue::BindingState(BindingState::Unbound)
                {
                    saw_unbound = true;
                }
                if name.as_deref() == Some("fmt")
                    && self.1.fact(node, SyntaxProperty::BindingAccess)?
                        == SyntaxValue::BindingAccess(BindingAccess::Declaration)
                    && let NodeLookup::Found(outer) =
                        self.1.semantic_edge(node, SemanticEdge::Shadowed)
                {
                    assert_eq!(
                        self.1.node_kind(outer),
                        syntax_types::kind_bits(Kind::Node(Node::ImportSpec))
                    );
                    saw_shadow = true;
                }
            }
            children.0.clear();
            self.1.children(node, &mut children);
            for child in children.0.iter().rev().copied() {
                stack.push(child);
            }
        }
        assert_ne!(self.1.comments().len(), 0_usize);
        assert!(saw_init_alt && saw_builtin && saw_unbound && saw_shadow && saw_scope);
        self.0.verified += 1_usize;
        Ok(())
    }
}

#[test]
fn bindings_support_redeclarations_builtins_bom_scope_id_and_storage_reuse() {
    let src = concat!(
        "\u{feff}package p\n",
        "// bom comment\n",
        "import \"fmt\"\n",
        "func init() { _ = fmt.Sprint(len(externalSym)) }\n",
        "func init() { fmt := 1; _ = fmt }\n",
    );
    let adapter = ts_go_factory::new(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = ReuseConsumer { verified: 0_usize };
    // Run twice on the same TsGoStorage to verify clean reset and reuse of bindings & comments.
    assert_eq!(
        open_go(&adapter, &mut consumer, &mut storage, src.as_bytes()),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        open_go(&adapter, &mut consumer, &mut storage, src.as_bytes()),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(consumer.verified, 2_usize);
}

#[test]
fn parenthesized_expressions_preserve_binding_uses_through_comments() {
    let src = concat!(
        "package p\n\n",
        "type S struct { Field int }\n\n",
        "func f(x int) int {\n",
        "    return (/* c */ x)\n",
        "}\n\n",
        "func g(x int, y int, z int) S {\n",
        "    (/* c1 */ /* c2 */ y) = (/* c3 */ x)\n",
        "    (/* c4 */ z)++\n",
        "    return S{/* c5 */ Field: z}\n",
        "}\n",
    );
    let nodes = audit_go(src);
    let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
    let param_decl_kind = syntax_types::kind_bits(Kind::Node(Node::ParameterDeclaration));

    // `func f(x int) int { return (/* c */ x) }` must record `BindingReads = 1` and `Read`.
    let f_param_x_pos = src.find("func f(x int)").expect("f param offset") + 7_usize;
    let f_param_x = nodes
        .iter()
        .find(|item| {
            item.kind == ident_kind
                && usize::try_from(u32::from(item.span.start)) == Ok(f_param_x_pos)
        })
        .expect("f param x present");
    assert_eq!(f_param_x.access, Some(BindingAccess::Declaration));
    assert_eq!(f_param_x.reads, Some(1_i64));

    let find_ident = |pos: usize, label: &str| {
        nodes
            .iter()
            .find(|item| {
                item.kind == ident_kind && usize::try_from(u32::from(item.span.start)) == Ok(pos)
            })
            .expect(label)
    };
    let f_ret_x_pos = src.find("(/* c */ x)").expect("f return offset") + 9_usize;
    let f_ret_x = find_ident(f_ret_x_pos, "f return x present");
    assert_eq!(f_ret_x.access, Some(BindingAccess::Read));
    assert_eq!(f_ret_x.decl_kind, Some(param_decl_kind));

    // Parenthesized LHS with multiple comments `(/* c1 */ /* c2 */ y) = (/* c3 */ x)`.
    let g_y_lhs_pos = src.find("/* c2 */ y)").expect("g lhs y offset") + 9_usize;
    let g_y_lhs = find_ident(g_y_lhs_pos, "g lhs y present");
    assert_eq!(g_y_lhs.access, Some(BindingAccess::Write));
    assert_eq!(g_y_lhs.writes, Some(1_i64));

    // Parenthesized inc target `(/* c4 */ z)++` plus read in `S{/* c5 */ Field: z}`.
    let g_z_inc_pos = src.find("(/* c4 */ z)++").expect("g z inc offset") + 10_usize;
    let g_z_inc = find_ident(g_z_inc_pos, "g z inc present");
    assert_eq!(g_z_inc.access, Some(BindingAccess::ReadWrite));
    assert_eq!(g_z_inc.reads, Some(2_i64));
    assert_eq!(g_z_inc.writes, Some(1_i64));

    // Struct literal field label with leading comment `S{/* c5 */ Field: z}` is NOT a var read.
    let field_label_pos = src.find("Field: z").expect("field label offset");
    let field_label = nodes.iter().find(|item| {
        item.kind == ident_kind
            && usize::try_from(u32::from(item.span.start)) == Ok(field_label_pos)
    });
    assert!(
        field_label.is_none_or(|item| item.access.is_none()),
        "struct literal field label after comment must not be recorded as a binding reference"
    );
}
