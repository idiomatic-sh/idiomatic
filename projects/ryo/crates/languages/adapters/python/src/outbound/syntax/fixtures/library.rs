//! The test view of the semantic model: a file parsed and walked by the `ruff_python_parser` adapter's fixtures, with the model
//! built on the first ask, as the production per-file view builds it.
use crate::domain::model_view::types::{Analysed, FillBuffers, PythonFile};
use crate::domain::node::types::{SyntaxFile, Wholeness};
use crate::domain::syntax::types::Kind;
use crate::fixtures::reading::Cell;
use ryo_language::NameText;

use crate::domain::model::types::{AnnotatedDeclarations, BindingAnnotationTiming};
use crate::domain::model_lexical::constants::MODULE;

use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::interface::ModelViewServicePort as _;
use crate::domain::model_view::types::{Built, ModelPart, ModelRead, SemanticModel};
use crate::domain::standard_library::types::TargetVersion;
use crate::domain::syntax::constants::{
    MODULE_FUTURE_ANNOTATIONS, MODULE_FUTURE_ANNOTATIONS_ENABLED,
};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::adapters::ruff_python_parser::schemas_test as model_walk;

use crate::settings::Settings;
use std::io::Result as IoResult;
use std::path::{Path, PathBuf};

use ruff_python_ast::{AnyNodeRef, Mod};
use ruff_python_parser::Parsed;
use ryo_language::Count;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::Position;
use ryo_language::PropertyText;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::SyntaxCompleteness;

/// Parse a module at the selected Python target.
pub(crate) fn module(source: &str, settings: Settings) -> Parsed<Mod> {
    model_walk::parsed(source, settings)
}
/// The buffers a test keeps between files: the node table and the model.
#[derive(Debug)]
pub(crate) struct ModelFixture<T> {
    /// The node table of the file in hand.
    pub(crate) table: T,
    /// The model, refilled per file.
    pub(crate) model: SemanticModel,
    /// The settings the files are parsed under.
    pub(crate) settings: Settings,
}
impl<T: TreeRead> ModelFixture<T> {
    /// Open the syntax tree with the same quiet kit as this model fixture.
    pub(crate) fn new(trees: &impl FileTrees<File = T>) -> Self {
        Self {
            table: trees.empty(),
            model: SemanticModel::default(),
            settings: Settings::default(),
        }
    }
}

/// The per-file view of one parsed file.
#[derive(Debug)]
pub(crate) struct FixtureView<'f> {
    /// The node table.
    pub(crate) table: &'f FileColumns,
    /// The nodes with their parents and the ends of their subtrees, as the model reads them.
    pub(crate) tree: TypedTree<'f, 'f>,
    /// The file's number.
    pub(crate) file: FileId,
    /// The model.
    pub(crate) model: &'f mut SemanticModel,
    /// Which parts of the model this file has built.
    pub(crate) built: Built,
    /// How many times a filler asked for the model.
    pub(crate) asked: Count,
}

impl FixtureView<'_> {
    /// Borrow the indexed file for row projection without rebuilding the syntax.
    pub(crate) fn projection<'a>(
        &'a mut self,
        text: &'a str,
        buffers: &'a mut FillBuffers,
    ) -> PythonFile<'a> {
        PythonFile {
            syntax: SyntaxFile {
                table: self.table,
                tree: self.tree,
                nodes: self.tree.nodes,
                text: NameText::from(text),
                file: self.file,
                completeness: Wholeness {
                    syntax: SyntaxCompleteness::Complete,
                    lexical: SyntaxCompleteness::Complete,
                },
            },
            target: Settings::default().target_version().into(),
            model: self.model,
            built: self.built,
            analysed: Analysed::default(),
            buffers,
        }
    }

    /// Build only the requested stage and read the file.
    pub(crate) fn semantics(&mut self, part: ModelPart) -> ModelRead<'_> {
        self.asked = Count::from(usize::from(self.asked).saturating_add(1_usize));
        crate::fixtures::contracts::model_builder(QuietKit).built(
            self.model,
            &mut self.built,
            part,
            self.tree,
        );
        ModelRead {
            model: self.model,
            table: self.table,
            tree: self.tree,
            file: self.file,
            syntax: SyntaxCompleteness::Complete,
        }
    }
}

/// Parses `source`, walks it into the fixture's table, and lends the file's view to `visit`.
pub(crate) fn viewed(
    fixture: &mut ModelFixture<impl TreeRead>,
    source: &str,
    file: FileId,
    visit: &mut dyn FnMut(&mut FixtureView<'_>),
) {
    let parsed = model_walk::parsed(source, fixture.settings);
    let indexed = IndexedModel::new(fixture, &parsed);
    visit(&mut indexed.view(fixture, file));
}

/// Borrow the parsed nodes while owning their traversal columns.
pub(crate) struct IndexedModel<'a> {
    nodes: Vec<AnyNodeRef<'a>>,
    parents: Vec<Position>,
    ends: Vec<Position>,
}

impl<'a> IndexedModel<'a> {
    /// Prepare one file without borrowing its model while testing individual operations.
    pub(crate) fn new(fixture: &mut ModelFixture<impl TreeRead>, parsed: &'a Parsed<Mod>) -> Self {
        let nodes = model_walk::walked(&mut fixture.table, parsed);
        fixture.model.target = TargetVersion::from(fixture.settings.target_version());
        let (parents, ends) = crate::fixtures::outline(fixture.table.as_ref());
        Self {
            nodes,
            parents,
            ends,
        }
    }

    /// Lend the same typed tree to contract tests and callback fixtures.
    pub(crate) fn view<'v>(
        &'v self,
        fixture: &'v mut ModelFixture<impl TreeRead>,
        file: FileId,
    ) -> FixtureView<'v> {
        let table = fixture.table.as_ref();
        let model = &mut fixture.model;
        let postponed = matches!(fixture.table.property_of(MODULE, MODULE_FUTURE_ANNOTATIONS), PropertyText::Recorded(value) if <&str>::from(value) == MODULE_FUTURE_ANNOTATIONS_ENABLED);
        let annotations = if postponed {
            BindingAnnotationTiming::Deferred
        } else {
            BindingAnnotationTiming::Immediate
        };
        let declarations = if matches!(fixture.table.property_of(MODULE, crate::domain::syntax::constants::MODULE_ANNOTATED_DECLARATIONS), PropertyText::Recorded(value) if <&str>::from(value) == crate::domain::syntax::constants::MODULE_DECLARATIONS_DECLARED)
        {
            AnnotatedDeclarations::Declared
        } else {
            AnnotatedDeclarations::Unbound
        };
        let tree = TypedTree {
            segments: &[],
            parents: &self.parents,
            ends: &self.ends,
            nodes: &self.nodes,
            annotations,
            declarations,
        };
        FixtureView {
            table,
            tree,
            file,
            model,
            built: Built::default(),
            asked: Count::from(0),
        }
    }
}

/// How the library walks its own tree of a file.
#[must_use = "caller invokes the returned walk function on sample source"]
pub(crate) fn walk() -> fn(&str) -> Vec<(Kind, String)> {
    crate::outbound::syntax::adapters::ruff_python_parser::fixtures::walk::walked
}

/// How the library compares its oracle view of a file.
#[must_use = "caller invokes the returned oracle function on sample source"]
pub(crate) fn oracle() -> fn(&str, &[Vec<Cell>]) -> Vec<String> {
    crate::outbound::syntax::adapters::ruff_python_parser::fixtures::oracle::oracle
}

/// Every Python source under the language's fixtures, with its path under them: the relations' inputs, the corpus and the
/// parser's suite, the files it refuses among them. In the order of their paths.
///
/// # Errors
///
/// When a fixture folder or file cannot be read.
pub(crate) fn fixture_sources() -> IoResult<Vec<(String, Vec<u8>)>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut folders: Vec<PathBuf> = vec![root.clone()];
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "py" || extension == "pyi")
            {
                let shown = path
                    .strip_prefix(&root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .into_owned();
                found.push((shown, std::fs::read(&path)?));
            } else {
                // Any other file is no Python source: an expected-rows file, a notice, a manifest.
            }
        }
    }
    found.sort();
    Ok(found)
}
