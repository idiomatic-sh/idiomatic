//! The `ra_ap_syntax` adapter of the syntax port: runs the port's contract and holds the adapter's
//! trees against every `.rast` dump pinned under `tests/fixtures/standard/`.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::fields::interface::FieldsServicePort as _;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    NUMERIC_KIND, NUMERIC_SUFFIX, NUMERIC_VALUE, OPAQUE_MACROS,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, OpaqueMacros, ParserScratch};
use crate::domain::tokens::types::Token;
use crate::domain::{fields, labels};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::decode::RewrittenNumber;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort as _;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{CommentDemand, FactRequest, FileFacts};
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxDemand;
use ryo_language::walk::concepts::syntax_visit::schema::{ChildKinds, SyntaxNode, VisitDecision};

use ryo_language::ElementForm;

use ryo_language::ByteSpan;
use ryo_language::Element;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::PropertyText;
use ryo_language::TokenDemand;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreeReportsServicePort as _;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::{GrammarClosure, KindBits};
use std::fmt::Write;
use std::io::Result as IoResult;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// Completed production passes, in completion order.
#[derive(Clone, Debug, Default)]
struct RustPassLog(Arc<Mutex<Vec<PointName>>>);

impl Instruments for RustPassLog {
    type Start = PointName;
    fn enter(&self, point: PointName) -> PointName {
        point
    }
    fn leave(&self, start: PointName, _counts: &[MeasurementCount]) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(start);
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

impl RustPassLog {
    fn completed(&self) -> Vec<PointName> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Inputs exercised by the `ra_ap_syntax` adapter tests.
#[derive(Clone, Copy)]
enum Input {
    /// Validate every declared bound on an unpruned stream.
    GrammarClosures,
    /// Only nonopaque macro calls start the expansion pass, once per file.
    StreamPasses,
    /// Compares every pinned `.rast` tree under `tests/fixtures/standard/` against our walk.
    Pinned,
    /// Negative control: comparing a source against a different standard dump reports a difference.
    NegativeControl(&'static str, &'static str),
    /// A file starting with a UTF-8 BOM parses cleanly with zero diagnostics and preserved offsets.
    Utf8BomClean,
}

/// Adapter test cases following the crate's `CASES` table shape.
/// Case input type.
const STANDARD: &str = "tests/fixtures/standard";
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("closed_productions_bound_all_emitted_descendants"),
        word: Word::Succeeds,
        input: || Input::GrammarClosures,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("stream_once_and_expand_nested_macro_arguments_as_a_single_batch"),
        word: Word::Succeeds,
        input: || Input::StreamPasses,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("every_pinned_standard_tree_matches_our_walk"),
        word: Word::Succeeds,
        input: || Input::Pinned,
        expect: Expect::Value(""),
    },
    Case {
        name: CaseName("a_different_tree_is_a_difference"),
        word: Word::Succeeds,
        input: || Input::NegativeControl("fn alpha() {}", "SOURCE_FILE\n  FN\n"),
        expect: Expect::Value("difference"),
    },
    Case {
        name: CaseName("utf8_bom_parses_cleanly_as_leading_trivia"),
        word: Word::Succeeds,
        input: || Input::Utf8BomClean,
        expect: Expect::Value("clean_bom"),
    },
];

/// Feed the real streamed adapter with the kit selected by the test.
fn recorded_tree<I>(source: &str, kit: I) -> (impl TreeRead, ParserScratch)
where
    I: Instruments + Default,
{
    let adapter = super::factory::new(
        OpaqueMacros(&OPAQUE_MACROS),
        kit.clone(),
        crate::lib_test::wiring::roles(
            kit.clone(),
            ryo_language::author::concepts::keys::factory::new(kit),
        )
        .decoded,
    );
    // Record tree publication separately from parser passes.
    crate::outbound::syntax::fixtures::contract::parsed(&adapter, I::default(), source.as_bytes())
}

fn nodes_only_preserves_node_spans_through_macro_arguments() {
    let adapter = super::factory::new(
        OpaqueMacros(&OPAQUE_MACROS),
        QuietKit,
        crate::lib_test::wiring::roles(
            QuietKit,
            ryo_language::author::concepts::keys::factory::new(QuietKit),
        )
        .decoded,
    );
    let source = br#"fn f(){ let s = "a"; call!(v + 2); }"#;
    let nodes = |demand| {
        let (tree, _scratch) = crate::outbound::syntax::fixtures::contract::projected(
            &adapter, QuietKit, source, demand,
        );
        let view = tree.as_ref();
        let result = crate::outbound::syntax::fixtures::contract::positions(view)
            .filter_map(|at| {
                if tree.form_of(at) == ElementForm::Token {
                    assert_eq!(demand, TokenDemand::WithTokens);
                    return None;
                }
                let element = Element::from((view, at));
                Some((element.kind, element.span))
            })
            .collect::<Vec<_>>();
        assert!(result.len() > 1);
        result
    };
    assert_eq!(
        nodes(TokenDemand::NodesOnly),
        nodes(TokenDemand::WithTokens)
    );
}

/// Formats `source`'s tree in rust-analyzer's `.rast` dump format.
fn printed(source: &str) -> String {
    let (elements, _scratch) = recorded_tree(source, QuietKit);
    let mut levels: Vec<usize> = Vec::new();
    let mut out = String::new();
    // A .rast dump describes the source before the separate macro argument pass.
    let first_expansion = elements
        .embedded_segments()
        .next()
        .map(|segment| segment.root);
    for at in crate::outbound::syntax::fixtures::contract::preorder(elements.as_ref())
        .into_iter()
        .take_while(|&at| Some(at) != first_expansion)
    {
        let parent = Element::from((elements.as_ref(), at)).parent;
        let level = if parent == at {
            0
        } else {
            usize::try_from(u32::from(parent))
                .ok()
                .and_then(|place| levels.get(place))
                .map_or(0, |above| above + 1)
        };
        if elements.form_of(at) == ElementForm::Node {
            levels.push(level);
        }
        let kind = syntax_types::kind_of(Element::from((elements.as_ref(), at)).kind);
        let name = <&str>::from(syntax_types::kind_name(kind))
            .to_uppercase()
            .replace('-', "_");
        out.push_str(&"  ".repeat(level));
        out.push_str(&name);
        if elements.form_of(at) == ElementForm::Token {
            let from =
                usize::try_from(u32::from(Element::from((elements.as_ref(), at)).span.start))
                    .unwrap_or(0);
            let to = usize::try_from(u32::from(Element::from((elements.as_ref(), at)).span.end))
                .unwrap_or(0);
            let slice = source.get(from..to).unwrap_or_default();
            let _written = Write::write_fmt(&mut out, format_args!(" {slice:?}"));
        }
        out.push('\n');
    }
    out
}

/// Returns the first differing line between our tree of `source` and the pinned `.rast` `dump`.
fn difference(source: &str, dump: &str) -> Option<String> {
    let ours = printed(source);
    let theirs: Vec<&str> = dump
        .lines()
        .take_while(|line| !line.starts_with("error "))
        .collect();
    let mine: Vec<&str> = ours.lines().collect();
    (0..mine.len().max(theirs.len())).find_map(|place| {
        let (have, standard) = (mine.get(place), theirs.get(place));
        (have != standard).then(|| {
            format!(
                "line {}: we have `{}`, the standard has `{}`",
                place + 1,
                have.copied().unwrap_or_default(),
                standard.copied().unwrap_or_default()
            )
        })
    })
}

/// Collects every `.rast` file beneath `dir` in sorted path order.
fn collect_rasts(dir: &Path, out: &mut Vec<PathBuf>) -> IoResult<()> {
    let entries = std::fs::read_dir(dir)?;
    let mut paths: Vec<PathBuf> = entries
        .collect::<IoResult<Vec<_>>>()?
        .into_iter()
        .map(|item| item.path())
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_rasts(&path, out)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rast") {
            out.push(path);
        } else {
            // Skip non-.rast files such as README.md or NOTICE.
        }
    }
    Ok(())
}

/// Resolves the matching `.rs` source path for a pinned `.rast` dump under `tests/fixtures/standard/`.
fn source_for_rast(fixtures_root: &Path, standard_root: &Path, rast: &Path) -> Option<PathBuf> {
    if rast.extension()? != "rast" {
        return None;
    }
    let rel = rast.strip_prefix(standard_root).ok()?;
    if rel.starts_with("corpus") || rel.starts_with("suite") {
        Some(fixtures_root.join(rel.with_extension("rs")))
    } else {
        Some(
            fixtures_root
                .join("relations")
                .join(rel.with_extension(""))
                .join("input.rs"),
        )
    }
}

/// Runs all pinned `.rast` comparisons under `tests/fixtures/standard/`.
fn check_pinned_standard() -> String {
    let fixtures_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let standard_root = Path::new(env!("CARGO_MANIFEST_DIR")).join(STANDARD);
    let mut rasts = Vec::new();
    if let Err(error) = collect_rasts(&standard_root, &mut rasts) {
        return format!(
            "unreadable standard dir {}: {error}",
            standard_root.display()
        );
    }
    assert!(
        !rasts.is_empty(),
        "tests/fixtures/standard must hold pinned .rast files"
    );
    let mut differences = Vec::new();
    for rast in rasts {
        let Some(source_path) = source_for_rast(&fixtures_root, &standard_root, &rast) else {
            differences.push(format!("unmapped: {}", rast.display()));
            continue;
        };
        let Ok(source) = std::fs::read_to_string(&source_path) else {
            differences.push(format!("unreadable source: {}", source_path.display()));
            continue;
        };
        let Ok(expected) = std::fs::read_to_string(&rast) else {
            differences.push(format!("unreadable dump: {}", rast.display()));
            continue;
        };
        if let Some(diff) = difference(&source, &expected) {
            differences.push(format!("mismatch: {}: {diff}", rast.display()));
        }
    }
    differences.join("; ")
}

/// Executes one adapter test scenario.
fn subject(scenario: Input) -> &'static str {
    match scenario {
        Input::GrammarClosures => {
            check_closures(&crate::fixtures::contracts::walk());
            "ok"
        }
        Input::StreamPasses => {
            let log = RustPassLog::default();
            let stream = PointName::from(
                "ryo_rust::outbound::syntax::adapters::ra_ap_syntax::passes::writer::RustPassesReader.stream_file",
            );
            let expand = PointName::from(
                "ryo_rust::outbound::syntax::adapters::ra_ap_syntax::passes::arguments::RustPassesReader.expand_arguments",
            );
            let read = PointName::from(
                "ryo_rust::outbound::syntax::adapters::ra_ap_syntax::adapter::SyntaxRaApSyntaxAdapter.read",
            );
            for source in ["fn run() {}", "stringify!(a);"] {
                let _tree = recorded_tree(source, log.clone());
                assert_eq!(log.completed(), [stream, read]);
            }
            let (tree, _) = recorded_tree("m!(inner!(a)); n!(b);", log.clone());
            // Source hosts m and n precede generated nodes. FIFO expansion writes the nested
            // host inner, then b from the second source host, and only then inner's argument a.
            let references: Vec<_> =
                crate::outbound::syntax::fixtures::contract::positions(tree.as_ref())
                    .filter(|&at| {
                        <&str>::from(syntax_types::kind_name(syntax_types::kind_of(
                            Element::from((tree.as_ref(), at)).kind,
                        ))) == "name-ref"
                    })
                    .map(|at| u32::from(Element::from((tree.as_ref(), at)).span.start))
                    .collect();
            assert_eq!(references, [0, 15, 3, 18, 10]);
            assert_eq!(log.completed(), [stream, expand, read]);
            "ok"
        }
        Input::Pinned => {
            let diff = check_pinned_standard();
            Box::leak(diff.into_boxed_str())
        }
        Input::NegativeControl(source, pinned) => {
            if difference(source, pinned).is_some() {
                "difference"
            } else {
                "same"
            }
        }
        Input::Utf8BomClean => {
            let source = "\u{feff}fn main() {}";
            let (elements, _) = recorded_tree(source, QuietKit);
            let diags = usize::from(FileSummary::from(elements.as_ref()).errors);
            let first_token = *Element::from((elements.as_ref(), Position::from(0)))
                .children
                .first()
                .expect("BOM token");
            let fn_start =
                crate::outbound::syntax::fixtures::contract::positions(elements.as_ref())
                    .find(|&pos| {
                        <&str>::from(syntax_types::kind_name(syntax_types::kind_of(
                            Element::from((elements.as_ref(), pos)).kind,
                        ))) == "fn-kw"
                    })
                    .map(|pos| u32::from(Element::from((elements.as_ref(), pos)).span.start));
            let bom_span = (
                u32::from(Element::from((elements.as_ref(), first_token)).span.start),
                u32::from(Element::from((elements.as_ref(), first_token)).span.end),
            );
            if diags == 0 && bom_span == (0, 3) && fn_start == Some(3) {
                "clean_bom"
            } else {
                "broken_bom"
            }
        }
    }
}

/// Check both lexical suffixes and the selected binary64 spelling through parser output.
fn check_numbers(decoded: impl Decoded + Send + Sync + 'static, float: &str) {
    let adapter = super::factory::new(OpaqueMacros(&OPAQUE_MACROS), QuietKit, decoded);
    let (tree, _) = crate::outbound::syntax::fixtures::contract::parsed(
        &adapter,
        QuietKit,
        b"fn f(){let a=0xff_u16;let b=1_0.5f64;}",
    );
    let numbers = crate::outbound::syntax::fixtures::contract::positions(tree.as_ref())
        .filter_map(|at| {
            let PropertyText::Recorded(kind) = tree.property_of(at, NUMERIC_KIND) else {
                return None;
            };
            let PropertyText::Recorded(value) = tree.property_of(at, NUMERIC_VALUE) else {
                panic!("missing numeric value")
            };
            let PropertyText::Recorded(suffix) = tree.property_of(at, NUMERIC_SUFFIX) else {
                panic!("missing suffix")
            };
            Some((
                <&str>::from(kind),
                <&str>::from(value),
                <&str>::from(suffix),
            ))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        numbers,
        [("integer", "255", "u16"), ("float", float, "f64")]
    );
}

/// An invalid number contributes no properties, and the next valid number still decodes.
fn check_invalid_numbers() {
    for raw in [
        "0x",
        "1wrong",
        "340282366920938463463374607431768211456u128",
    ] {
        let source = format!("fn f(){{let x=({raw},7);}}");
        let (tree, _) = recorded_tree(&source, QuietKit);
        let literals = crate::outbound::syntax::fixtures::contract::positions(tree.as_ref())
            .filter(|at| {
                syntax_types::kind_of(Element::from((tree.as_ref(), *at)).kind)
                    == Kind::Node(Node::Literal)
            })
            .collect::<Vec<_>>();
        let [bad, good] = literals[..] else {
            panic!("expected both literal nodes for {raw}")
        };
        for key in [NUMERIC_KIND, NUMERIC_VALUE, NUMERIC_SUFFIX] {
            assert_eq!(
                tree.property_of(bad, key),
                PropertyText::Unrecorded,
                "{raw}"
            );
        }
        assert_eq!(
            tree.property_of(good, NUMERIC_VALUE),
            PropertyText::Recorded("7".into())
        );
    }
}

#[test]
fn succeeds() {
    parsed_comment_bodies_exclude_delimiters_and_keep_bom_offsets(
        &crate::fixtures::contracts::walk(),
    );
    native_stream_matches_grammar_fields_and_delivers_operators_at_enter(
        &crate::fixtures::contracts::walk(),
    );
    nodes_only_preserves_node_spans_through_macro_arguments();
    reused_worker_projects_only_requested_segments();
    check_invalid_numbers();
    check_numbers(
        crate::lib_test::wiring::roles(
            QuietKit,
            ryo_language::author::concepts::keys::factory::new(QuietKit),
        )
        .decoded,
        "10.5",
    );
    check_numbers(
        RewrittenNumber {
            decoder: crate::lib_test::wiring::roles(
                QuietKit,
                ryo_language::author::concepts::keys::factory::new(QuietKit),
            )
            .decoded,
            writes: Arc::default(),
            checks: Arc::default(),
        },
        "10.500",
    );
    crate::outbound::syntax::fixtures::contract::check(|opaque| {
        super::factory::new(
            opaque,
            QuietKit,
            crate::lib_test::wiring::roles(
                QuietKit,
                ryo_language::author::concepts::keys::factory::new(QuietKit),
            )
            .decoded,
        )
    });
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn reused_worker_projects_only_requested_segments() {
    crate::outbound::syntax::fixtures::contract::check_projection(&super::factory::new(
        OpaqueMacros(&OPAQUE_MACROS),
        QuietKit,
        ryo_language::author::concepts::decoded::factory::new(QuietKit),
    ));
}

#[derive(Default)]
struct GrammarTrace {
    grammar: Vec<GrammarClosure>,
    skip: Option<KindBits>,
    comments: bool,
    nodes: Vec<(SyntaxNode, u32)>,
    stack: Vec<usize>,
}

impl SyntaxVisitServicePort for GrammarTrace {
    fn requests(&mut self, _output: &mut Vec<FactRequest>) -> Result<CommentDemand, WalkError> {
        Ok(if self.comments {
            CommentDemand::Requested
        } else {
            CommentDemand::Dormant
        })
    }
    fn wants_children(&self, _kind: KindBits) -> SyntaxDemand {
        SyntaxDemand::Skip
    }
    fn token_kinds(&self) -> ChildKinds {
        ChildKinds(u64::MAX)
    }
    fn visit_leaf(&mut self, node: SyntaxNode, end: u32) {
        if self.begin_node(
            u16::try_from(node.kind).expect("valid kind").into(),
            ChildKinds(0),
        ) == VisitDecision::Enter
        {
            self.enter(node);
        }
        self.leave(end);
    }
    fn begin_node(&mut self, kind: KindBits, _children: ChildKinds) -> VisitDecision {
        if self.skip == Some(kind) {
            VisitDecision::SkipSubtree
        } else {
            VisitDecision::Enter
        }
    }
    fn wants_fields(&self, _parent: KindBits) -> SyntaxDemand {
        SyntaxDemand::Resolve
    }
    fn wants_tag(&self, _kind: KindBits) -> SyntaxDemand {
        SyntaxDemand::Resolve
    }
    fn token_demand(&self, _kind: KindBits, _: u32, _: u32) -> TokenDemand {
        TokenDemand::WithTokens
    }
    fn enter(&mut self, node: SyntaxNode) {
        let kind = u16::try_from(node.kind).expect("kind");
        for (depth, &owner) in self.stack.iter().rev().enumerate() {
            let root = self.nodes[owner].0.kind;
            if let Some(row) = self.grammar.iter().find(|row| u32::from(row.root) == root) {
                assert!(
                    row.descendants.contains(&kind),
                    "missing descendant {kind} under {root}"
                );
                assert!(
                    depth != 0 || row.children.contains(&kind),
                    "missing child {kind} under {root}"
                );
            }
        }
        assert!(
            self.nodes
                .last()
                .is_none_or(|(prior, _)| prior.id < node.id)
        );
        self.stack.push(self.nodes.len());
        self.nodes.push((node, 0));
    }
    fn leave(&mut self, end: u32) {
        let index = self.stack.pop().expect("balanced leave");
        assert!(self.nodes[index].0.start <= end);
        self.nodes[index].1 = end;
    }
}

fn native_stream_matches_grammar_fields_and_delivers_operators_at_enter<Worker>(worker: &Worker)
where
    Worker: SyntaxStreamServicePort,
{
    let grammar = fields::factory::new(QuietKit, labels::factory::new(QuietKit));
    let input = "#![warn(x)]\n#[deny(y)] fn one() {}\nfn two() {}";
    let mut annotated = GrammarTrace {
        grammar: worker.grammar().grammar,
        ..GrammarTrace::default()
    };
    let mut annotations = FileFacts::default();
    let result = Worker::Session::from((worker, &mut annotated, &mut Default::default()))
        .visit(
            "sample".into(),
            input.as_bytes().into(),
            TokenDemand::NodesOnly,
            &mut annotations,
        )
        .expect("annotation scopes");
    assert_eq!(result, ryo_language::SyntaxAcceptance::Accepted);
    let spelling = |span: ByteSpan| {
        let start = usize::try_from(u32::from(span.start)).expect("offset");
        let end = usize::try_from(u32::from(span.end)).expect("offset");
        input.get(start..end).expect("annotation range")
    };
    let annotations = annotations.annotations;
    assert_eq!(annotations.len(), 2);
    assert_eq!(spelling(annotations[0].span), "#![warn(x)]");
    assert_eq!(spelling(annotations[0].owner), input);
    assert_eq!(spelling(annotations[1].span), "#[deny(y)]");
    assert_eq!(spelling(annotations[1].owner), "#[deny(y)] fn one() {}");
    for source in [
        "fn sum(a:i32,b:i32)->i32{a+b*2}",
        "impl X for Y { fn f(){ if a { b() } else { c() } } }",
        "\u{feff}fn f(){ for x in 0..3 { let _ = x.1.0; } }",
    ] {
        let mut trace = GrammarTrace::default();
        let acceptance = Worker::Session::from((worker, &mut trace, &mut Default::default()))
            .visit(
                "sample".into(),
                source.as_bytes().into(),
                TokenDemand::NodesOnly,
                &mut FileFacts::default(),
            )
            .expect("valid file");
        assert_eq!(acceptance, ryo_language::SyntaxAcceptance::Accepted);
        assert_eq!(trace.stack.len(), 0);
        let mut full = GrammarTrace::default();
        let status = Worker::Session::from((worker, &mut full, &mut Default::default()))
            .visit(
                "sample".into(),
                source.as_bytes().into(),
                TokenDemand::WithTokens,
                &mut FileFacts::default(),
            )
            .expect("valid file");
        assert_eq!(status, acceptance);
        assert_eq!(full.stack.len(), 0);
        for (id, (node, _)) in full.nodes.iter().enumerate() {
            assert_eq!(usize::try_from(node.id), Ok(id));
        }
        let boundary = usize::from(worker.grammar().node_kinds);
        full.nodes
            .retain(|(node, _)| usize::try_from(node.kind).expect("kind") < boundary);
        assert_eq!(trace.nodes, full.nodes);
        let (tree, scratch) = recorded_tree(source, QuietKit);
        let role = grammar.classify(&scratch.boundaries);
        let mut nodes = crate::outbound::syntax::fixtures::contract::positions(tree.as_ref())
            .filter(|at| tree.form_of(*at) == ElementForm::Node);
        // The recorded tree numbers productions densely before its token segment.
        for (index, (node, end)) in trace.nodes.iter().enumerate() {
            let at = nodes.next().expect("grammar node");
            let element = Element::from((tree.as_ref(), at));
            assert_eq!(usize::try_from(u32::from(at)), Ok(index));
            assert_eq!(node.kind, u32::from(u16::from(element.kind)));
            assert_eq!(node.start, u32::from(element.span.start));
            assert_eq!(*end, u32::from(element.span.end));
            assert_eq!(
                node.field,
                u32::from(u16::from(role(tree.as_ref(), at))),
                "{node:?}"
            );
        }
        assert_eq!(nodes.next(), None);
        if source.contains('+') {
            let tags: Vec<_> = trace
                .nodes
                .iter()
                .filter(|(node, _)| node.tag != 0)
                .map(|(node, _)| syntax_types::kind_of(node.tag.into()))
                .collect();
            assert_eq!(tags, [Kind::Token(Token::Plus), Kind::Token(Token::Star)]);
        }
    }
}

fn parsed_comment_bodies_exclude_delimiters_and_keep_bom_offsets<W>(worker: &W)
where
    W: SyntaxStreamServicePort,
{
    let input = "\u{feff}// line\n// line\r\n/* block */";
    let mut trace = GrammarTrace {
        comments: true,
        ..GrammarTrace::default()
    };
    let mut facts = FileFacts::default();
    let result = W::Session::from((worker, &mut trace, &mut Default::default()))
        .visit(
            "sample".into(),
            input.as_bytes().into(),
            TokenDemand::NodesOnly,
            &mut facts,
        )
        .expect("comments");
    assert_eq!(result, ryo_language::SyntaxAcceptance::Accepted);
    let spelling = |span: ByteSpan| {
        let start = usize::try_from(u32::from(span.start)).expect("offset");
        let end = usize::try_from(u32::from(span.end)).expect("offset");
        input.get(start..end).expect("original comment range")
    };
    assert_eq!(facts.comments.len(), 3);
    assert_eq!(u32::from(facts.comments[0].span.start), 3);
    assert_eq!(spelling(facts.comments[0].span), "// line");
    assert_eq!(spelling(facts.comments[0].body), " line");
    assert_eq!(spelling(facts.comments[1].body), " line");
    assert_eq!(spelling(facts.comments[2].span), "/* block */");
    assert_eq!(spelling(facts.comments[2].body), " block ");
}

fn check_closures<W>(worker: &W)
where
    W: SyntaxStreamServicePort,
{
    let input = r#"#[cfg(test)] pub use crate::{self, a::b as c}; type Alias<'a, T, const N: usize> where T: Copy = [&'a T; N]; #[doc = concat!("a", "b")] fn f() {}"#;
    let grammar = worker.grammar().grammar;
    assert_ne!(grammar, []);
    let mut full = GrammarTrace {
        grammar,
        ..GrammarTrace::default()
    };
    let mut pruned = GrammarTrace {
        skip: Some(syntax_types::kind_bits(Kind::Node(Node::Use))),
        ..GrammarTrace::default()
    };
    for trace in [&mut full, &mut pruned] {
        let mut facts = FileFacts::default();
        assert_eq!(
            W::Session::from((worker, trace, &mut Default::default())).visit(
                "sample".into(),
                input.as_bytes().into(),
                TokenDemand::WithTokens,
                &mut facts,
            ),
            Ok(ryo_language::SyntaxAcceptance::Accepted)
        );
    }
    let after = full.nodes[1].1;
    assert_eq!(
        pruned.nodes[1..],
        full.nodes
            .iter()
            .copied()
            .filter(|(node, _)| node.start >= after)
            .collect::<Vec<_>>()
    );
}
