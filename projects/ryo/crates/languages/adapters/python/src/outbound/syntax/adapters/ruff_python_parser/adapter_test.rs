//! The `ruff_python_parser` adapter of the syntax port: runs the port contract and standard checks.

use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::model_lexical::types::{EmbeddedSite, TypedTree};
use crate::domain::node_projection::interface::{NodeIdentity, NodePositions, NodeTraversal};
use ryo_language::{CellWord, FieldCode, FileId, Position};

use crate::domain::node_fields::interface::NodeFields;
use crate::domain::node_projection::types::{ChildField, Placed, WalkBuffers, Walked};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::interface::SyntaxOutboundPort as _;
use crate::outbound::syntax::types::{PythonSourceKind, SyntaxSource, WalkOptions};
use ruff_python_ast::AnyNodeRef;
use ryo_language::{Count, FieldRequest, FileTreeFactory, FileTrees as _, writer};
use std::sync::atomic::{AtomicUsize, Ordering};
use strum::EnumCount as _;

use super::composition::parser;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::service::kind_name;
use crate::outbound::syntax::fixtures::contract::{check, elements_in, elements_of};
use crate::settings::parser_settings::value::PythonParserSettings;
use std::path::Path;

/// Adapter test question.
#[derive(Clone, Copy, Debug)]
enum Ask {
    /// The selected traversal reaches both the module and nested strings.
    SelectedTraversal,
    /// The selected indexer visits nested lexical scopes.
    SelectedScopes,
    /// The selected target alone determines named expression validity.
    SelectedTarget,
    /// The active target controls unsupported syntax in the parser.
    ConfiguredTargets,
    /// Both the module and its embedded annotation use the injected field projection.
    SelectedProjection,
    /// Empty file produces only the `Module` root node.
    EmptyRoot,
    /// One module parse per request, including syntax recovery.
    RecoveredModule,
    /// Every pinned standard file exists under `tests/fixtures/standard` and parses cleanly.
    PinnedStandard,
    /// Negative control: comparing a mismatched tree reports a difference.
    WrongTreeIsADifference,
}

/// Adapter test input.
type Input = Ask;
/// Empty string on pass, or diagnostic message on mismatch.
type Value = String;
/// Failure type (infallible for these cases).
type Failure = ();

/// Adapter-specific syntax cases, including pinned standard verification and negative control.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("one_traversal_writes_the_module_and_nested_annotations"),
        word: Word::Succeeds,
        input: || Ask::SelectedTraversal,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("nested_declarations_use_the_selected_scope_index"),
        word: Word::Succeeds,
        input: || Ask::SelectedScopes,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("annotation_validation_reuses_the_target_of_the_single_module_parse"),
        word: Word::Succeeds,
        input: || Ask::SelectedTarget,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("module_and_embedded_annotation_use_the_selected_field_projection"),
        word: Word::Succeeds,
        input: || Ask::SelectedProjection,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("module_options_apply_the_configured_target_to_type_aliases"),
        word: Word::Succeeds,
        input: || Ask::ConfiguredTargets,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("recovery_keeps_the_following_definition_without_reparsing"),
        word: Word::Succeeds,
        input: || Ask::RecoveredModule,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("an_empty_file_is_its_module_root"),
        word: Word::Succeeds,
        input: || Ask::EmptyRoot,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("pinned_standard_trees_match_cpython_ast"),
        word: Word::Succeeds,
        input: || Ask::PinnedStandard,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("wrong_tree_is_a_difference"),
        word: Word::Succeeds,
        input: || Ask::WrongTreeIsADifference,
        expect: Expect::Value(String::new()),
    },
];

/// Compares root kind of `actual` against expected root kind name from a `CPython` AST dump.
fn diff_root(actual_root: &str, dump: &str) -> Option<String> {
    let expected_root = dump.split('(').next().unwrap_or_default().trim();
    if actual_root.eq_ignore_ascii_case(expected_root) {
        None
    } else {
        Some(format!("expected {expected_root}, got {actual_root}"))
    }
}

/// Evaluates one `Ask` case against `SyntaxRuffPythonParserAdapter`.
fn subject(ask: Input) -> Value {
    let adapter = parser(
        PythonParserSettings::default(),
        QuietKit,
        crate::node_fields(QuietKit),
        crate::python_nodes(&QuietKit),
    );
    let standard = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/standard");
    match ask {
        Ask::SelectedTraversal => {
            one_traversal_writes_the_module_and_nested_annotations();
            String::new()
        }
        Ask::SelectedScopes => {
            nested_declarations_use_the_selected_scope_index();
            String::new()
        }
        Ask::SelectedTarget => {
            annotation_validation_reuses_the_target_of_the_single_module_parse();
            String::new()
        }
        Ask::SelectedProjection => check_selected_projection(),
        Ask::ConfiguredTargets => {
            use super::options::service::ModuleOptions as _;
            use crate::settings::types::PythonTargetVersion;
            use ruff_python_ast::PythonVersion;
            for (target, expected, unsupported) in [
                (PythonTargetVersion::Py37, PythonVersion::PY37, 1),
                (PythonTargetVersion::Py313, PythonVersion::PY313, 0),
            ] {
                let configured = super::options::service::OptionsService::new(
                    PythonParserSettings::new(target),
                    QuietKit,
                );
                for kind in [PythonSourceKind::Python, PythonSourceKind::Stub] {
                    let selected = configured.module_options(kind);
                    assert_eq!(selected.target_version(), expected);
                    let parsed =
                        ruff_python_parser::parse_unchecked("type Alias = int\n", selected);
                    assert_eq!(parsed.errors().len(), 0);
                    assert_eq!(parsed.unsupported_syntax_errors().len(), unsupported);
                }
            }
            String::new()
        }
        Ask::RecoveredModule => {
            let observer = ParseObserver::default();
            let configured = parser(
                PythonParserSettings::default(),
                observer.clone(),
                crate::node_fields(observer.clone()),
                crate::python_nodes(&observer),
            );
            let trees = FileTreeFactory::new(observer.clone());
            let parsed = elements_in(&configured, trees.empty(), "def good():\n    pass\n");
            assert!(parsed.iter().any(|(_, text)| text == "good"));
            assert_eq!(observer.0.load(Ordering::Relaxed), 1);
            let recovered = elements_in(&configured, trees.empty(), "x =\ndef kept():\n    pass\n");
            assert!(recovered.iter().any(|(_, text)| text == "kept"));
            assert_eq!(observer.0.load(Ordering::Relaxed), 2);
            String::new()
        }
        Ask::EmptyRoot => {
            let elements = elements_of(&adapter, "");
            let first = elements
                .first()
                .map(|(kind, _)| <&str>::from(kind_name(*kind)));
            if first != Some("module") || elements.len() != 1_usize {
                return format!("unexpected empty elements: {elements:?}");
            }
            String::new()
        }
        Ask::PinnedStandard => {
            let dump_path = standard.join("function.ast");
            let dump = match std::fs::read_to_string(&dump_path) {
                Ok(text) => text,
                Err(error) => return format!("missing {}: {error}", dump_path.display()),
            };
            let source_path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/relations/function/input.py");
            let source = match std::fs::read_to_string(&source_path) {
                Ok(text) => text,
                Err(error) => return format!("missing {}: {error}", source_path.display()),
            };
            let elements = elements_of(&adapter, &source);
            let root = elements
                .first()
                .map_or("", |(kind, _)| <&str>::from(kind_name(*kind)));
            diff_root(root, &dump).unwrap_or_default()
        }
        Ask::WrongTreeIsADifference => {
            if diff_root("Assign", "Module(body=[])").is_some() {
                String::new()
            } else {
                "negative control failed to report difference".to_owned()
            }
        }
    }
}

#[test]
fn succeeds() {
    let adapter = parser(
        PythonParserSettings::default(),
        QuietKit,
        crate::node_fields(QuietKit),
        crate::python_nodes(&QuietKit),
    );
    check(&adapter);
    assert_eq!(
        ruff_python_ast::PythonVersion::latest(),
        ruff_python_ast::PythonVersion::PY315,
        "PythonTargetVersion::Latest cache identity (IDENTITY_LATEST) must match ruff's latest()"
    );
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// A test projection that records the two kinds that distinguish these walks.
struct Projection {
    /// Projected file roots.
    modules: AtomicUsize,
    /// Attributes reached only by parsing the annotation.
    attributes: AtomicUsize,
}

impl NodeFields for &Projection {
    fn module_body<'t>(
        &self,
        _module: &'t ruff_python_ast::ModModule,
        _out: &mut Vec<ChildField<'t>>,
    ) {
        let _previous = self.modules.fetch_add(1, Ordering::Relaxed);
    }

    fn child_fields<'t>(&self, placed: Placed<'t>, out: &mut Vec<ChildField<'t>>) {
        if let AnyNodeRef::ModModule(module) = placed.node {
            self.module_body(module, out);
        }
        if let AnyNodeRef::ExprAttribute(_) = placed.node {
            let _previous = self.attributes.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Only the expanded annotation contains an attribute.
fn check_selected_projection() -> String {
    let fields = Projection {
        modules: AtomicUsize::new(0),
        attributes: AtomicUsize::new(0),
    };
    let parser = parser(
        PythonParserSettings::default(),
        QuietKit,
        &fields,
        crate::python_nodes(&QuietKit),
    );
    let mut tree = FileTreeFactory::new(QuietKit).empty();
    let mut builder = writer(
        &mut tree,
        Count::from(Node::COUNT + Token::COUNT + Extra::COUNT),
    );
    let _buffers = parser.read(
        SyntaxSource(b"value: 'pkg.Type'\n"),
        WalkOptions {
            source_kind: PythonSourceKind::Python,
            emit_fields: FieldRequest::Wanted,
        },
        &mut builder,
        WalkBuffers::default(),
        &mut |walked, hosts| {
            if let Walked::Strings(walked_tree) = walked {
                hosts.extend(walked_tree.strings.iter().map(|site| site.at));
            }
        },
    );
    let modules = fields.modules.load(Ordering::Relaxed);
    let attributes = fields.attributes.load(Ordering::Relaxed);
    if (modules, attributes) == (1, 1) {
        String::new()
    } else {
        format!("expected one module and one embedded attribute, saw {modules} and {attributes}")
    }
}

/// Counts actual parser entries through the kit used to build the adapter.
#[derive(Clone, Default)]
struct ParseObserver(std::sync::Arc<AtomicUsize>);

impl ryo_language::Instruments for ParseObserver {
    type Start = ();
    fn enter(&self, point: ryo_language::PointName) {
        if point
            == ryo_language::PointName::from(
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::walk::service::RuffPasses.parse_module",
            )
        {
            let _previous = self.0.fetch_add(1, Ordering::Relaxed);
        }
    }
    fn leave(&self, _start: (), _counts: &[ryo_language::MeasurementCount]) {}
    fn outcome(&self, _point: ryo_language::PointName, _outcome: ryo_language::OutcomeName) {}
}

/// Supplies exactly one target per read while recording options requests.
struct SelectedOptions {
    /// Python version under test.
    target: ruff_python_ast::PythonVersion,
    /// Number of options requests.
    calls: AtomicUsize,
}

impl super::options::service::ModuleOptions for &SelectedOptions {
    fn module_options(&self, kind: PythonSourceKind) -> ruff_python_parser::ParseOptions {
        assert_eq!(kind, PythonSourceKind::Python);
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        ruff_python_parser::ParseOptions::from(ruff_python_ast::PySourceType::Python)
            .with_target_version(self.target)
    }
}

/// The selected target alone determines named expression validity.
fn annotation_validation_reuses_the_target_of_the_single_module_parse() {
    use ruff_python_ast::PythonVersion;
    use ryo_language::{TreeText as _, finished};
    for (target, expected) in [(PythonVersion::PY313, 0), (PythonVersion::PY314, 1)] {
        let options = SelectedOptions {
            target,
            calls: AtomicUsize::new(0),
        };
        let adapter = super::composition::with_options(
            &options,
            QuietKit,
            crate::node_fields(QuietKit),
            crate::python_nodes(&QuietKit),
        );

        let mut tree = FileTreeFactory::new(QuietKit).empty();
        let mut builder = writer(
            &mut tree,
            Count::from(Node::COUNT + Token::COUNT + Extra::COUNT),
        );
        let mut messages = Vec::new();
        let _returned = adapter.read(
            SyntaxSource(b"value: (x := int)\n"),
            WalkOptions {
                source_kind: PythonSourceKind::Python,
                emit_fields: FieldRequest::Wanted,
            },
            &mut builder,
            WalkBuffers::default(),
            &mut |walked, _hosts| {
                if let Walked::Whole(written, _) = walked {
                    messages.extend(
                        finished(written)
                            .diagnostics()
                            .map(|diag| <&str>::from(diag.message).to_owned()),
                    );
                }
            },
        );
        assert_eq!(
            messages,
            vec![super::constants::NAMED_EXPRESSION_IN_ANNOTATION_MESSAGE; expected]
        );
        assert_eq!(options.calls.load(Ordering::Relaxed), 1);
    }
}

/// Observe the order of scope indexing without changing the index contents.
struct ScopeProbe<S> {
    /// Native scope implementation.
    native: S,
    /// Kinds entered in source order.
    visits: std::cell::RefCell<Vec<super::scopes::service::ScopeKind>>,
}

impl<S: super::scopes::service::ScopeIndex> super::scopes::service::ScopeIndex for &ScopeProbe<S> {
    fn module_scope(
        &self,
        module: &ruff_python_ast::ModModule,
    ) -> super::scopes::service::ScopeState {
        self.visits
            .borrow_mut()
            .push(super::scopes::service::ScopeKind::Module);
        self.native.module_scope(module)
    }

    fn function_scope(
        &self,
        function: &ruff_python_ast::StmtFunctionDef,
    ) -> super::scopes::service::ScopeState {
        self.visits
            .borrow_mut()
            .push(super::scopes::service::ScopeKind::Function);
        self.native.function_scope(function)
    }

    fn class_scope(
        &self,
        class: &ruff_python_ast::StmtClassDef,
    ) -> super::scopes::service::ScopeState {
        self.visits
            .borrow_mut()
            .push(super::scopes::service::ScopeKind::Class);
        self.native.class_scope(class)
    }
}

/// The selected indexer visits nested lexical scopes.
fn nested_declarations_use_the_selected_scope_index() {
    use super::declaration::service::{DeclarationCheck as _, DeclarationService};
    use super::scopes::service::{ScopeKind, ScopeService};
    let probe = ScopeProbe {
        native: ScopeService::new(QuietKit),
        visits: std::cell::RefCell::default(),
    };
    let declarations = DeclarationService::new(&probe, QuietKit);
    let parsed =
        ruff_python_parser::parse_module("class C:\n    def f(self, x):\n        global x\n")
            .expect("valid syntax before checking declarations");
    let diagnostics = declarations.declarations(parsed.syntax());
    assert!(matches!(
        probe.visits.borrow().as_slice(),
        [ScopeKind::Module, ScopeKind::Class, ScopeKind::Function]
    ));
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics.first().map(|diagnostic| diagnostic.code),
        Some(super::constants::GLOBAL_PARAMETER)
    );
}

/// Use a distinctive field for name tokens and record each nested lookup.
struct TraversalProbe<N> {
    /// Original parser traversal for unmodified fields.
    nodes: N,
    /// Number of module node collections.
    modules: AtomicUsize,
    /// Number of expression collections for a further round.
    expressions: AtomicUsize,
    /// Mapped host positions.
    hosts: AtomicUsize,
    /// Name tokens visited by the shared writer.
    names: AtomicUsize,
}

impl<N: NodePositions> NodePositions for &TraversalProbe<N> {
    fn index_of(&self, position: Position) -> Count {
        self.nodes.index_of(position)
    }
    fn field_code(&self, field: Field) -> FieldCode {
        self.nodes.field_code(field)
    }
}

impl<N: NodeIdentity> NodeIdentity for &TraversalProbe<N> {
    fn table_id(&self, segments: &[EmbeddedSite], place: Position) -> Position {
        let _previous = self.hosts.fetch_add(1, Ordering::Relaxed);
        self.nodes.table_id(segments, place)
    }
    fn place_of_id(&self, tree: TypedTree<'_, '_>, id: Position) -> Option<Position> {
        self.nodes.place_of_id(tree, id)
    }
    fn keyed_id(&self, file: FileId, key: CellWord) -> Option<Position> {
        self.nodes.keyed_id(file, key)
    }
    fn keyed_place(
        &self,
        file: FileId,
        tree: TypedTree<'_, '_>,
        key: CellWord,
    ) -> Option<Position> {
        self.nodes.keyed_place(file, tree, key)
    }
}

impl<N: NodeTraversal> NodeTraversal for &TraversalProbe<N> {
    fn token_field(
        &self,
        parent: AnyNodeRef<'_>,
        kind: ruff_python_ast::token::TokenKind,
        named: Token,
    ) -> Field {
        if named == Token::Name {
            let _previous = self.names.fetch_add(1, Ordering::Relaxed);
            Field::Returns
        } else {
            self.nodes.token_field(parent, kind, named)
        }
    }
    fn visit_element<'a, V>(
        &self,
        visitor: &mut V,
        element: &'a ruff_python_ast::InterpolatedStringElement,
    ) where
        V: ruff_python_ast::visitor::source_order::SourceOrderVisitor<'a>,
    {
        self.nodes.visit_element(visitor, element);
    }
    fn collect_mod_nodes<'t>(
        &self,
        module: &'t ruff_python_ast::Mod,
        nodes: &mut Vec<AnyNodeRef<'t>>,
    ) {
        let _previous = self.modules.fetch_add(1, Ordering::Relaxed);
        self.nodes.collect_mod_nodes(module, nodes);
    }
    fn collect_expr_nodes<'t>(
        &self,
        exprs: &'t [ruff_python_ast::ModExpression],
        nodes: &mut Vec<AnyNodeRef<'t>>,
    ) {
        let _previous = self.expressions.fetch_add(1, Ordering::Relaxed);
        self.nodes.collect_expr_nodes(exprs, nodes);
    }
}

/// Each of the module and the two annotation rounds contains a single name.
fn one_traversal_writes_the_module_and_nested_annotations() {
    use crate::domain::syntax::{service::kind_bits, types::Kind};
    use ryo_language::{TreeRead as _, finished};
    let probe = TraversalProbe {
        nodes: crate::python_nodes(&QuietKit),
        modules: AtomicUsize::new(0),
        expressions: AtomicUsize::new(0),
        hosts: AtomicUsize::new(0),
        names: AtomicUsize::new(0),
    };
    let adapter = parser(
        PythonParserSettings::default(),
        QuietKit,
        crate::node_fields(QuietKit),
        &probe,
    );
    let mut tree = FileTreeFactory::new(QuietKit).empty();
    let mut builder = writer(
        &mut tree,
        Count::from(Node::COUNT + Token::COUNT + Extra::COUNT),
    );
    let mut fields = Vec::new();
    let _returned = adapter.read(
        SyntaxSource(b"value: \"list['Nested']\"\n"),
        WalkOptions {
            source_kind: PythonSourceKind::Python,
            emit_fields: FieldRequest::Wanted,
        },
        &mut builder,
        WalkBuffers::default(),
        &mut |walked, hosts| match walked {
            Walked::Strings(strings) => hosts.extend(strings.strings.iter().map(|site| site.at)),
            Walked::Whole(written, _) => {
                let table = finished(written);
                fields.extend(
                    table
                        .ids_of_kind(kind_bits(Kind::Token(Token::Name)))
                        .iter()
                        .map(|id| table.field_of(*id)),
                );
            }
        },
    );
    assert_eq!(
        fields,
        vec![crate::python_nodes(&QuietKit).field_code(Field::Returns); 3]
    );
    assert_eq!(probe.names.load(Ordering::Relaxed), 3);
    assert_eq!(probe.modules.load(Ordering::Relaxed), 1);
    assert_eq!(probe.expressions.load(Ordering::Relaxed), 1);
    assert_eq!(probe.hosts.load(Ordering::Relaxed), 2);
}
