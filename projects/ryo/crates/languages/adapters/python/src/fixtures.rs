//! Private typed fixtures of the Python provider for unit tests.
use crate::domain::model::types::{AnnotatedDeclarations, BindingAnnotationTiming};
use crate::domain::model_declarations::interface::{
    BindingScopesServicePort, ModelDeclarationsServicePort,
};
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_flow::interface::ModelFlowServicePort;
use crate::domain::model_lexical::interface::{BuildLexicalServicePort, ModelLexicalServicePort};
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_names::interface::{FindNameServicePort, ModelNamesServicePort};
use crate::domain::model_resolution::interface::{
    ModelResolutionServicePort, ResolveNameServicePort,
};
use crate::domain::model_schedule::interface::ModelScheduleServicePort;
use crate::domain::model_view::interface::{BindingPasses, ModelViewServicePort};
use crate::domain::node::types::{SyntaxFile, Wholeness};
use crate::fixtures::contract::QuietKit;
use crate::settings::{PythonTargetVersion, Settings};
use crate::types::ModelLookups;
use contract::{ConfiguredFixture, SelectedFixture};
use contract::{Fixtures, Unfilled};
use reading::Expected;
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, TraversalSignal};
use ruff_python_ast::{
    AnyNodeRef, HasNodeIndex as _, InterpolatedStringElement, Mod, NodeIndex, PySourceType,
};
use ruff_python_parser::ParseOptions;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort as _;
use serde::{Deserialize, Deserializer};

pub(crate) mod contract;
pub(crate) mod contracts;

pub(crate) mod kinds;
#[cfg(test)]
pub(crate) mod manifest;
#[cfg(test)]
pub(crate) mod project;
#[cfg(test)]
pub(crate) mod reading;
pub(crate) mod relations;

/// The fixtures of the language.
#[must_use = "caller inspects the language fixture bundle"]
pub(crate) fn expected() -> Fixtures {
    Fixtures {
        kinds: kinds::shown(),
        relations: stated_relations(),
        manifests: Vec::new(),
        unfilled: stated_unfilled(),
    }
}

/// The rows each relation read from trees is held to.
#[cfg(not(bless))]
fn stated_relations() -> Vec<Expected> {
    relations::expected()
}

/// The rows each relation read from trees is held to: none while they are written (`--bless`).
#[cfg(bless)]
fn stated_relations() -> Vec<Expected> {
    Vec::new()
}

/// The columns of the relations the language reads that its fixtures cannot show filled.
#[cfg(not(bless))]
fn stated_unfilled() -> Vec<Unfilled> {
    relations::unfilled()
}

/// The columns its fixtures cannot show filled: none while the rows are written (`--bless`).
#[cfg(bless)]
fn stated_unfilled() -> Vec<Unfilled> {
    Vec::new()
}

// Source-declared targets of the pinned Python parser suite, confined to fixture setup.

/// Only target selection is part of this fixture contract; other upstream options stay unchanged.
#[derive(Deserialize)]
struct Options {
    /// A present declaration must be a string, and duplicate declarations are refused by serde.
    #[serde(default, rename = "target-version", deserialize_with = "target")]
    target: Option<String>,
}

/// Distinguish an absent target from an explicitly invalid null/non-string value.
fn target<'de, D>(input: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    String::deserialize(input).map(Some)
}

/// Validate the leading fixture metadata before creating a parser or calling either reference.
fn declared_target(text: &str) -> Result<Option<String>, String> {
    let mut declared = None;
    for line in text.lines() {
        let line = line.trim();
        if !line.is_empty() && !line.starts_with('#') {
            break;
        }
        if !line.starts_with("# parse_options") {
            continue;
        }
        if declared.is_some() {
            return Err("duplicate parse_options declaration".to_owned());
        }
        let json = line
            .strip_prefix("# parse_options:")
            .ok_or_else(|| "malformed parse_options declaration".to_owned())?;
        if !json.trim_start().starts_with('{') {
            return Err("parse_options must be a JSON object".to_owned());
        }
        let options: Options = serde_json::from_str(json)
            .map_err(|error| format!("malformed parse_options JSON: {error}"))?;
        declared = Some(options.target);
    }
    Ok(declared.flatten())
}

/// Construct the language for a validated target.
fn configured<I>(
    target: PythonTargetVersion,
    instruments: I,
) -> Result<ConfiguredFixture<impl NumberedServicePort, impl LinkedServicePort>, String>
where
    I: Instruments,
{
    let settings = Settings::new(target);
    let language = contracts::linked(
        instruments.clone(),
        instruments.clone(),
        settings,
        &contracts::ordinary(instruments),
    )
    .map_err(|error| format!("failed to link configured Python target: {error}"))?;
    Ok(ConfiguredFixture { language })
}

/// Choose an explicit immutable fixture target; an absent declaration retains the caller's default.
///
/// # Errors
///
/// Returns the malformed declaration, unsupported target, or link error.
pub(crate) fn select<I>(
    text: &str,
    instruments: I,
) -> Result<SelectedFixture<impl NumberedServicePort, impl LinkedServicePort>, String>
where
    I: Instruments,
{
    let Some(target) = declared_target(text)? else {
        return Ok(SelectedFixture::Inherit);
    };
    let version = match target.as_str() {
        "3.7" => PythonTargetVersion::Py37,
        "3.8" => PythonTargetVersion::Py38,
        "3.9" => PythonTargetVersion::Py39,
        "3.10" => PythonTargetVersion::Py310,
        "3.11" => PythonTargetVersion::Py311,
        "3.12" => PythonTargetVersion::Py312,
        "3.13" => PythonTargetVersion::Py313,
        "3.14" => PythonTargetVersion::Py314,
        "3.15" => PythonTargetVersion::Py315,
        _ => return Err(format!("unsupported fixture target-version {target:?}")),
    };
    Ok(SelectedFixture::Configured(configured(
        version,
        instruments,
    )?))
}

// Generated Python sources of a size asked for, in several shapes: what the growth harness and the fillers' bench hold the
// language's fillers to. A source is one piece of text written again and again, each time with its own names, so its elements
// (nodes and tokens) grow in step with the pieces and a filler that pairs the names of a file, or reads a whole scope for each
// of its names, shows at four times the size.

/// The shape of a generated source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GrownShape {
    /// Statements one after another at the top of the module, of every construct a relation reads: imports, literals of every
    /// kind, the three ways to format a string, a string read as a type, calls, a decorated function with every kind of
    /// parameter, a class with a base, a name bound twice and a name deleted.
    Statements,
    /// Scopes in scopes: a class holding a method holding a function holding a lambda and a comprehension, each reading the
    /// names of the scopes around it.
    Scopes,
    /// One expression as long as the file: a list display whose items are operations, calls, subscripts and conditionals.
    Expression,
    /// Many names in one scope: one function that binds, binds again and reads name after name.
    Names,
    /// Statements the parser refuses, one on each line.
    Errors,
}

/// Every shape.
pub(crate) const SHAPES: [GrownShape; 5] = [
    GrownShape::Statements,
    GrownShape::Scopes,
    GrownShape::Expression,
    GrownShape::Names,
    GrownShape::Errors,
];

/// What stands for a piece's number in its text.
const NUMBER: &str = "{n}";

/// One piece of the `Statements` shape.
const STATEMENTS: &str = "import os.path as path_{n}
from collections import OrderedDict as ordered_{n}
value_{n} = {n} + 1.5  # number {n}
text_{n} = \"string {n}\"
value_{n} = [value_{n}, b\"bytes\", \"text %s and %5.2f\" % (value_{n}, {n}), \"{0} or {name:>4}\".format({n}, name=value_{n})]
label_{n}: \"list[int]\" = [f\"value {value_{n}!r:>8} told\", path_{n}.join(\"a\", \"b\"), len(value_{n}), {1: \"one\", 1.0: \"uno\", (1, 2): None}]
@staticmethod
def function_{n}(first, /, second=2, *rest, third, **more) -> \"int\":
    return first if second else third
class Class_{n}(ordered_{n}, metaclass=type):
    pass
del label_{n}
";

/// One piece of the `Scopes` shape.
const SCOPES: &str = "class Outer_{n}:
    limit_{n} = {n}
    def method_{n}(self, items_{n}):
        def inner_{n}(item):
            nonlocal items_{n}
            return (lambda extra: item + extra + self.limit_{n})([each for each in items_{n} if each])
        return {key: inner_{n}(key) for key in items_{n}}
";

/// How the `Expression` shape begins and ends: every piece is an item of the one list.
const EXPRESSION_ENDS: (&str, &str) = ("values = [\n", "]\n");

/// One piece of the `Expression` shape.
const EXPRESSION: &str = "    (value_{n} := {n}) + other_{n} * 2 if {n} else call_{n}(argument_{n}, key={n})[\"k\"].attribute,\n";

/// How the `Names` shape begins: every piece is in the one function.
const NAMES_START: &str = "def many():\n";

/// One piece of the `Names` shape.
const NAMES: &str = "    name_{n} = {n}\n    name_{n} = name_{n} + 1\n    print(name_{n})\n";

/// One piece of the `Errors` shape.
const ERRORS: &str = "value_{n} = other_{n} +\n";

/// How a shape is written: how it begins, its piece, how it ends, and how many elements one piece adds to a file.
struct Written {
    /// What the source begins with.
    start: &'static str,
    /// The piece written again and again.
    piece: &'static str,
    /// What the source ends with.
    end: &'static str,
    /// The elements one piece adds: its nodes and its tokens, as the language's walk counts them. Read from a walk of the
    /// shape; the contract's case of the sizes holds it.
    elements: usize,
}

/// How the shape `shape` is written.
const fn written(shape: GrownShape) -> Written {
    match shape {
        GrownShape::Statements => Written {
            start: "",
            piece: STATEMENTS,
            end: "",
            elements: 330,
        },
        GrownShape::Scopes => Written {
            start: "",
            piece: SCOPES,
            end: "",
            elements: 154,
        },
        GrownShape::Expression => Written {
            start: EXPRESSION_ENDS.0,
            piece: EXPRESSION,
            end: EXPRESSION_ENDS.1,
            elements: 60,
        },
        GrownShape::Names => Written {
            start: NAMES_START,
            piece: NAMES,
            end: "",
            elements: 37,
        },
        GrownShape::Errors => Written {
            start: "",
            piece: ERRORS,
            end: "",
            elements: 13,
        },
    }
}

/// How many pieces a source of the shape `shape` and of about `elements` elements holds: at least one.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn pieces(shape: GrownShape, elements: Count) -> Count {
    Count::from((usize::from(elements) / written(shape).elements).max(1))
}

/// A Python source of the shape `shape` with about `elements` elements (nodes and tokens, as the language's walk counts them):
/// its piece written `pieces(shape, elements)` times, each with its own number in its names.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn grown_source(shape: GrownShape, elements: Count) -> String {
    let form = written(shape);
    let mut text = String::from(form.start);
    for number in 0..usize::from(pieces(shape, elements)) {
        text.push_str(&form.piece.replace(NUMBER, &number.to_string()));
    }
    text.push_str(form.end);
    text
}

// A walked file for the tests of the concepts that read one: the source walked into a table by the language's own walk, and the
// typed nodes of a second parse numbered in the same order, which stand for the nodes the walk lends only inside a visit.

/// The shared literal used to check worker row projections.
pub(crate) const PERCENT_LITERAL: &str = "'%s'\n";

/// The visitor that numbers the nodes as the walk does: in the order it opens them, a format spec entered as the node it is.
struct Numbering<'n, 't>(&'n mut Vec<AnyNodeRef<'t>>);

impl<'t> SourceOrderVisitor<'t> for Numbering<'_, 't> {
    fn enter_node(&mut self, node: AnyNodeRef<'t>) -> TraversalSignal {
        let id = u32::try_from(self.0.len()).unwrap_or(u32::MAX);
        node.node_index().set(NodeIndex::from(id));
        self.0.push(node);
        TraversalSignal::Traverse
    }

    fn visit_interpolated_string_element(
        &mut self,
        interpolated_string_element: &'t InterpolatedStringElement,
    ) {
        let InterpolatedStringElement::Interpolation(interpolation) = interpolated_string_element
        else {
            ruff_python_ast::visitor::source_order::walk_interpolated_string_element(
                self,
                interpolated_string_element,
            );
            return;
        };
        if self
            .enter_node(AnyNodeRef::from(interpolated_string_element))
            .is_traverse()
        {
            self.visit_expr(&interpolation.expression);
            if let Some(spec) = &interpolation.format_spec
                && self
                    .enter_node(AnyNodeRef::from(spec.as_ref()))
                    .is_traverse()
            {
                for part in &spec.elements {
                    self.visit_interpolated_string_element(part);
                }
            }
        }
    }
}

/// The parent of each node of a finished table and where its subtree ends, by id: what the walk lends beside its typed nodes.
pub(crate) fn outline(table: &FileColumns) -> (Vec<Position>, Vec<Position>) {
    let count = u32::try_from(usize::from(FileSummary::from(table).nodes)).unwrap_or(u32::MAX);
    let parents: Vec<Position> = (0..count)
        .map(|id| Element::from((table, Position::from(id))).parent)
        .collect();
    let ends: Vec<Position> = (0..count)
        .map(|id| Element::from((table, Position::from(id))).subtree_end)
        .collect();
    (parents, ends)
}

/// Walks `source` and hands `read` the walked file.
///
/// # Panics
///
/// When the source is not walked or the parser refuses it: a test's source is Python the parser reads.
pub(crate) fn with_file<F>(source: &str, read: &mut F)
where
    F: FnMut(&SyntaxFile<'_>),
{
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let walked = SyntaxFixture::new(
        source,
        parsed.syntax(),
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
    );
    read(&walked.file());
}

/// Walked storage that keeps syntax borrowed throughout a contract check.
pub(crate) struct SyntaxFixture<'a, T> {
    source: &'a str,
    table: T,
    nodes: Vec<AnyNodeRef<'a>>,
    parents: Vec<Position>,
    ends: Vec<Position>,
}

impl<'a, T: TreeRead> SyntaxFixture<'a, T> {
    /// Number the typed nodes in the same order as the production walk.
    pub(crate) fn new(source: &'a str, syntax: &'a Mod, mut table: T) -> Self {
        let walk = contracts::walk();
        let mut scratch = walk.parser_scratch();
        let walked = contract::walked(
            &walk,
            "module.py",
            source.as_bytes(),
            &mut table,
            &mut scratch,
        );
        assert!(walked.is_ok(), "the source is walked");
        let mut nodes = Vec::new();
        let mut numbering = Numbering(&mut nodes);
        numbering.visit_mod(syntax);
        let (parents, ends) = outline(table.as_ref());

        Self {
            source,
            table,
            nodes,
            parents,
            ends,
        }
    }

    /// Lend the complete tree to a single projection.
    pub(crate) fn file(&self) -> SyntaxFile<'_> {
        let Self {
            source,
            table,
            nodes,
            parents,
            ends,
        } = self;
        SyntaxFile {
            table: table.as_ref(),
            nodes,
            tree: TypedTree {
                segments: &[],
                parents,
                ends,
                nodes,
                annotations: BindingAnnotationTiming::Immediate,
                declarations: AnnotatedDeclarations::Unbound,
            },
            text: NameText::from(*source),
            file: FileId::from(0_u32),
            completeness: Wholeness {
                syntax: SyntaxCompleteness::Complete,
                lexical: SyntaxCompleteness::Complete,
            },
        }
    }
}

/// Return the first string literal in the numbered source.
pub(crate) fn literal_id(file: &SyntaxFile<'_>) -> Position {
    let place = file
        .nodes
        .iter()
        .position(|node| matches!(node, AnyNodeRef::ExprStringLiteral(_)))
        .expect("source literal");
    Position::from(u32::try_from(place).expect("fixture position"))
}

/// Build a token with a logical spelling distinct from the source span.
/// The lookup under test is selected independently of the writer used here.
pub(crate) fn decoded_literal() -> impl TreeRead {
    let trees = ryo_provider_fixtures::trees(QuietKit);
    let mut tree = trees.empty();
    let writer = tree.writer(Count::from(2_usize));
    writer.enter_node(1_u16.into(), 0_u16.into(), 0_u32.into());
    writer.decoded_token(
        0_u16.into(),
        0_u16.into(),
        0_u32.into(),
        4_u32.into(),
        NameText::from("A"),
    );
    writer.leave_node(4_u32.into());
    let _published = writer.finished();
    tree
}

// Source-coverage law for the Python walk: its own-file tokens must span contiguous byte ranges
// from zero through the fixture length.

/// The id of an element by its index.
fn id(index: usize) -> Position {
    Position::from(u32::try_from(index).unwrap_or(u32::MAX))
}

/// Records one violated coverage invariant at `at`.
fn broken(found: &mut Vec<String>, law: &str, at: Position) {
    found.push(format!("{law} at {}", u32::from(at)));
}

/// Checks that Python's own-file tokens cover `0..length` contiguously with no gaps or overlaps.
#[must_use = "caller asserts the returned list of broken laws is empty"]
pub(crate) fn broken_laws(table: &FileColumns, _kinds: Count, length: Offset) -> Vec<String> {
    let mut found = Vec::new();
    let nodes = usize::from(FileSummary::from(table).nodes);
    let count = contract::walked_own_count(table);
    let mut reached = Offset::from(0_u32);
    for index in nodes..count {
        let at = id(index);
        let span = Element::from((table, at)).span;
        if usize::try_from(u32::from(Element::from((table, at)).parent)).unwrap_or(usize::MAX)
            >= nodes
        {
            broken(&mut found, "a token is under no node", at);
        }
        if span.start != reached || span.end < span.start {
            broken(&mut found, "the tokens leave a gap or go back", at);
        }
        reached = span.end;
    }
    if count > nodes && reached != length {
        broken(
            &mut found,
            "the tokens stop before the end of the file",
            id(count),
        );
    }
    found
}

impl<I, L, N, C, D, R> ModelLookups<I, L, N, C, D, R>
where
    I: Instruments,
    L: ModelLexicalServicePort + Clone + Send + Sync + 'static,
    N: ModelNamesServicePort,
    C: ModelDeclarationsServicePort + Clone + Send + Sync + 'static,
    D: ModelDefinitionsServicePort + Clone + Send + Sync + 'static,
    R: ModelResolutionServicePort + Clone + Send + Sync + 'static,
{
    /// Stream lexical observations into the selected name index.
    pub(crate) fn lexical_pass(
        &self,
    ) -> impl BuildLexicalServicePort + Clone + use<I, L, N, C, D, R> {
        self.lexical.clone()
    }
    /// Select scope redirection independently of the scanned syntax.
    pub(crate) fn declarations_pass<X, B>(&self, lexical: X, bindings: B) -> C::Pass<X, B, I>
    where
        X: ModelLexicalServicePort + Clone + Send + Sync,
        B: BindingScopesServicePort + Clone + Send + Sync,
    {
        C::Pass::from((lexical, bindings, self.instruments.clone()))
    }
    /// Bind spellings and ownership for one complete definition pass.
    pub(crate) fn definitions_pass<X, B, F>(
        &self,
        lexical: X,
        bindings: B,
        names: F,
    ) -> D::Pass<X, B, F, I>
    where
        X: ModelLexicalServicePort + Clone + Send + Sync,
        B: BindingScopesServicePort + Clone + Send + Sync,
        F: FindNameServicePort + Clone + Send + Sync,
    {
        D::Pass::from((lexical, bindings, names, self.instruments.clone()))
    }
    /// Traverse all reads using one selected name lookup.
    pub(crate) fn resolution_pass<X, B>(&self, lexical: X, resolution: B) -> R::Pass<X, B, I>
    where
        X: ModelLexicalServicePort + Clone + Send + Sync,
        B: ResolveNameServicePort + Clone + Send + Sync,
    {
        R::Pass::from((lexical, resolution, self.instruments.clone()))
    }
    /// Control flow using the same lexical and declaration readers.
    pub(crate) fn flow(&self) -> impl ModelFlowServicePort + Clone + use<I, L, N, C, D, R> {
        let kit = || self.instruments.clone();
        let frames = crate::domain::model_frames::factory::new(kit());
        let reaching = crate::domain::model_reaching::factory::new(
            self.lexical.clone(),
            self.definitions.clone(),
            self.declarations.clone(),
            frames.clone(),
            self.names.clone(),
            kit(),
        );
        crate::domain::model_flow::factory::new(
            self.lexical.clone(),
            self.definitions.clone(),
            self.declarations.clone(),
            frames,
            reaching,
            kit(),
        )
    }
    /// Default control schedule.
    pub(crate) fn schedule(&self) -> impl ModelScheduleServicePort + Clone + use<I, L, N, C, D, R> {
        crate::domain::model_schedule::factory::new(
            self.lexical.clone(),
            self.definitions.clone(),
            self.instruments.clone(),
        )
    }
    /// Default worker assembly.
    pub(crate) fn builder(
        &self,
    ) -> impl ModelViewServicePort<Instruments = I> + Clone + use<I, L, N, C, D, R> {
        crate::domain::model_view::factory::new(
            BindingPasses {
                lexical: self.lexical_pass(),
                declarations: self
                    .declarations_pass(self.lexical.clone(), self.declarations.clone()),
                definitions: self.definitions_pass(
                    self.lexical.clone(),
                    self.declarations.clone(),
                    self.names.clone(),
                ),
                resolution: self.resolution_pass(self.lexical.clone(), self.resolution.clone()),
            },
            self.schedule(),
            self.flow(),
            self.names.clone(),
            self.definitions.clone(),
            self.instruments.clone(),
        )
    }
}
