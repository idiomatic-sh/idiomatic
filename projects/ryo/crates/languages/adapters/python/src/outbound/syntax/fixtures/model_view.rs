//! The test view of the semantic model: a file parsed and walked by the `ruff_python_parser` adapter's fixtures, with the model
//! built on the first ask, as the production per-file view builds it.

use crate::domain::model::types::BindingAnnotationTiming;
use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::interface::BuildModel as _;
use crate::types::{PythonSemantics, SemanticProvider};

use crate::domain::model_view::interface::SemanticsAccess;
use crate::domain::model_view::types::{Built, ModelPart, ModelRead, SemanticModel};
use crate::domain::syntax::constants::{
    MODULE_FUTURE_ANNOTATIONS, MODULE_FUTURE_ANNOTATIONS_ENABLED,
};
use crate::settings::Settings;
use ryo_language::{Count, FileId, FileTree, PropertyText, TreeText as _};

/// The buffers a test keeps between files: the node table and the model.
#[derive(Debug)]
pub(crate) struct ModelFixture {
    /// The node table of the file in hand.
    pub(crate) table: FileTree<crate::fixtures::contract::QuietKit>,
    /// The model, refilled per file.
    pub(crate) model: SemanticModel,
    /// The settings the files are parsed under.
    pub(crate) settings: Settings,
}
impl ModelFixture {
    /// Open the syntax tree with the same quiet kit as this model fixture.
    pub(crate) fn new(
        trees: &impl ryo_language::FileTrees<Instruments = crate::fixtures::contract::QuietKit>,
    ) -> Self {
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
    pub(crate) table: &'f FileTree<crate::fixtures::contract::QuietKit>,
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

impl SemanticsAccess for FixtureView<'_> {
    type Builder =
        <PythonSemantics as SemanticProvider<crate::fixtures::contract::QuietKit>>::Builder;
    fn semantics(&mut self, part: ModelPart) -> ModelRead<'_, crate::fixtures::contract::QuietKit> {
        self.asked = Count::from(usize::from(self.asked).saturating_add(1_usize));
        Self::Builder::built(
            &crate::factory::model_builder(&crate::factory::model_lookups(
                ModelLexicalService,
                crate::fixtures::contract::QuietKit,
            )),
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
            syntax: ryo_language::SyntaxCompleteness::Complete,
        }
    }
}

/// Parses `source`, walks it into the fixture's table, and lends the file's view to `visit`.
pub(crate) fn viewed(
    fixture: &mut ModelFixture,
    source: &str,
    file: FileId,
    visit: &mut dyn FnMut(&mut FixtureView<'_>),
) {
    let parsed = module(source, fixture.settings);
    let indexed = IndexedModel::new(fixture, &parsed);
    visit(&mut indexed.view(fixture, file));
}

pub(crate) use crate::outbound::syntax::adapters::ruff_python_parser::fixtures::model_walk::parsed as module;

/// Borrow the parsed nodes while owning their traversal columns.
pub(crate) struct IndexedModel<'a> {
    nodes: Vec<ruff_python_ast::AnyNodeRef<'a>>,
    parents: Vec<ryo_language::Position>,
    ends: Vec<ryo_language::Position>,
}

impl<'a> IndexedModel<'a> {
    /// Prepare one file without borrowing its model while testing individual operations.
    pub(crate) fn new(
        fixture: &mut ModelFixture,
        parsed: &'a ruff_python_parser::Parsed<ruff_python_ast::Mod>,
    ) -> Self {
        let nodes =
            crate::outbound::syntax::adapters::ruff_python_parser::fixtures::model_walk::walked(
                &mut fixture.table,
                parsed,
            );
        fixture.model.target = crate::domain::standard_library::types::TargetVersion::from(
            fixture.settings.target_version(),
        );
        let (parents, ends) = crate::fixtures::syntax_files::outline(&fixture.table);
        Self {
            nodes,
            parents,
            ends,
        }
    }

    /// Lend the same typed tree to contract tests and callback fixtures.
    pub(crate) fn view<'v>(
        &'v self,
        fixture: &'v mut ModelFixture,
        file: FileId,
    ) -> FixtureView<'v> {
        let table = &fixture.table;
        let model = &mut fixture.model;
        let postponed = matches!(table.property_of(MODULE, MODULE_FUTURE_ANNOTATIONS), PropertyText::Recorded(value) if <&str>::from(value) == MODULE_FUTURE_ANNOTATIONS_ENABLED);
        let annotations = if postponed {
            BindingAnnotationTiming::Deferred
        } else {
            BindingAnnotationTiming::Immediate
        };
        let declarations = if matches!(table.property_of(MODULE, crate::domain::syntax::constants::MODULE_ANNOTATED_DECLARATIONS), PropertyText::Recorded(value) if <&str>::from(value) == crate::domain::syntax::constants::MODULE_DECLARATIONS_DECLARED)
        {
            crate::domain::model::types::AnnotatedDeclarations::Declared
        } else {
            crate::domain::model::types::AnnotatedDeclarations::Unbound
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
