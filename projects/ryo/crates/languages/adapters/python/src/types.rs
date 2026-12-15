//! Measurement points and semantic stage binding of the Python language provider.

use crate::domain::language::constants::{
    IDENTITY_PY37, IDENTITY_PY38, IDENTITY_PY39, IDENTITY_PY310, IDENTITY_PY311, IDENTITY_PY312,
    IDENTITY_PY313, IDENTITY_PY314, IDENTITY_PY315, POINT_PROJECT_CONTEXT, POINT_PROJECT_MANIFEST,
    POINT_WALK_FINISHED, POINT_WALK_MODEL, POINT_WALK_SYNTAX,
};
use crate::domain::standard_library::types::{PythonMajor, PythonMinor, TargetVersion};
use crate::settings::{PythonTargetVersion, Settings};
use ryo_language::{ParseConfigurationIdentity, PointName};

/// Measurement points emitted by the Python language provider during file walks and project reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PythonPoint {
    /// Parsing a Python file and writing its syntax tree into the file tree writer.
    WalkSyntax,
    /// Finishing the file tree writer for a walked Python file.
    WalkFinished,
    /// Expanding string annotations into embedded type expressions during a walk.
    WalkModel,
    /// Reading repository manifest files across Python package managers.
    ProjectManifest,
    /// Resolving module identity and package context below the repository root.
    ProjectContext,
}

impl From<PythonPoint> for PointName {
    fn from(point: PythonPoint) -> Self {
        match point {
            PythonPoint::WalkSyntax => Self::from(POINT_WALK_SYNTAX),
            PythonPoint::WalkFinished => Self::from(POINT_WALK_FINISHED),
            PythonPoint::WalkModel => Self::from(POINT_WALK_MODEL),
            PythonPoint::ProjectManifest => Self::from(POINT_PROJECT_MANIFEST),
            PythonPoint::ProjectContext => Self::from(POINT_PROJECT_CONTEXT),
        }
    }
}

/// The indexed view shared by direct reads and the lazy walk.
pub(crate) type IndexedFile<'f, I> = crate::domain::relations::types::PythonFile<
    'f,
    I,
    <PythonSemantics as SemanticProvider<I>>::Builder,
    <PythonSemantics as SemanticProvider<I>>::Nodes,
>;

/// The worker's readers for indexed files and lazy walk views.
pub(crate) struct PythonWalk<
    I: ryo_language::Instruments,
    R,
    U,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    Y,
> {
    /// Worker-selected grammar and field names.
    pub(crate) vocabulary: Y,
    /// Renderer shared by ordinary and lazy file callbacks.
    pub(crate) renderer: crate::domain::rendering::service::RenderingService<I, Voc>,
    /// Named indentation reader shared by indexed and lazy views.
    pub(crate) indentation: U,
    /// Recorder for direct relation calls.
    pub(crate) instruments: I,
    /// Syntax reader shared by relation items and format grammars.
    pub(crate) nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    /// String token projection shared with the source-based grammars.
    pub(crate) literals: <PythonSemantics as SemanticProvider<I>>::Literals<Voc>,
    /// Relation readers selected during worker construction.
    pub(crate) fills: R,
}

/// Static type selection for the linked provider's semantic stages.
pub(crate) trait SemanticProvider<I: ryo_language::Instruments> {
    /// Interpolation writer selected for the standard format grammar.
    type FStrings<Voc: crate::domain::model_names::interface::NameBatchServicePort>: crate::domain::standard_format_spec::interface::WriteFString
        + Send
        + Sync
        + 'static;
    /// One worker-selected projection for token and decoded literal consumers.
    type Literals<Voc: crate::domain::model_names::interface::NameBatchServicePort>: crate::domain::literal_facts::interface::WriteLiteralFacts
        + Clone
        + Send
        + Sync
        + 'static;
    /// Node access shared by the linked file readers.
    type Nodes: crate::domain::node::interface::NodeServicePort + Copy + Send + Sync + 'static;
    /// Declaration lookup for a chosen lexical policy.
    type Declarations<L: crate::domain::model_lexical::interface::ModelLexical>;
    /// Definition lookup for a chosen lexical policy.
    type Definitions<L: crate::domain::model_lexical::interface::ModelLexical>;
    /// Lexical resolution for a chosen lexical policy.
    type ModelResolution<L: crate::domain::model_lexical::interface::ModelLexical + Clone>: Clone;
    /// Semantic projections for direct readers for a chosen lexical policy.
    type Stages<L: crate::domain::model_lexical::interface::ModelLexical>;
    /// Builder stored on the walk and lent to file views.
    type Builder: crate::domain::model_view::interface::BuildModel<Instruments = I> + Clone;
}

/// Python provider's linked pass selection.
pub(crate) struct PythonSemantics;

impl From<PythonTargetVersion> for TargetVersion {
    fn from(version: PythonTargetVersion) -> Self {
        match version {
            PythonTargetVersion::Py37 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(7),
            },
            PythonTargetVersion::Py38 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(8),
            },
            PythonTargetVersion::Py39 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(9),
            },
            PythonTargetVersion::Py310 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(10),
            },
            PythonTargetVersion::Py311 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(11),
            },
            PythonTargetVersion::Py312 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(12),
            },
            PythonTargetVersion::Py313 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(13),
            },
            PythonTargetVersion::Py314 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(14),
            },
            PythonTargetVersion::Py315 | PythonTargetVersion::Latest => Self {
                major: PythonMajor(3),
                minor: PythonMinor(15),
            },
        }
    }
}

impl From<Settings> for ParseConfigurationIdentity<'static> {
    fn from(settings: Settings) -> Self {
        match settings.target_version() {
            PythonTargetVersion::Py37 => IDENTITY_PY37,
            PythonTargetVersion::Py38 => IDENTITY_PY38,
            PythonTargetVersion::Py39 => IDENTITY_PY39,
            PythonTargetVersion::Py310 => IDENTITY_PY310,
            PythonTargetVersion::Py311 => IDENTITY_PY311,
            PythonTargetVersion::Py312 => IDENTITY_PY312,
            PythonTargetVersion::Py313 => IDENTITY_PY313,
            PythonTargetVersion::Py314 => IDENTITY_PY314,
            PythonTargetVersion::Py315 | PythonTargetVersion::Latest => IDENTITY_PY315,
        }
    }
}

/// Dispatch manifest readers for the Python project model.
pub(crate) struct PythonManifests;

/// The composition root's shared model readers.
pub(crate) struct ModelLookups<
    I: ryo_language::Instruments,
    L: crate::domain::model_lexical::interface::ModelLexical + Clone,
> {
    /// Read syntax and scope positions.
    pub(crate) lexical: L,
    /// Intern and classify names.
    pub(crate) names: crate::domain::model_names::service::ModelNamesService,
    /// Redirect global and nonlocal bindings.
    pub(crate) declarations: <PythonSemantics as SemanticProvider<I>>::Declarations<L>,
    /// Read and route indexed definitions.
    pub(crate) definitions: <PythonSemantics as SemanticProvider<I>>::Definitions<L>,
    /// Resolve individual reads and the whole-file model.
    pub(crate) resolution: <PythonSemantics as SemanticProvider<I>>::ModelResolution<L>,
    /// Recorder supplied by the worker.
    pub(crate) instruments: I,
}

/// Immutable sources of Python's fixed words, in precedence order.
#[derive(Clone, Copy)]
pub(crate) struct FixedCatalog {
    /// Names written by the selected concept and relation readers.
    pub(crate) concepts: &'static [&'static [&'static str]],
    /// Builtins by language version.
    pub(crate) builtins: &'static [ryo_language::NameText<'static>],
    /// Attributes and module globals declared by Python.
    pub(crate) catalogs: &'static [&'static [crate::domain::lexical_facts::types::CatalogName]],
}

impl From<FixedCatalog> for ryo_language::FixedNames {
    fn from(sources: FixedCatalog) -> Self {
        let mut stated = std::collections::HashSet::new();
        let names = sources
            .catalogs
            .iter()
            .copied()
            .flatten()
            .map(|entry| entry.name);
        Self(
            sources
                .concepts
                .iter()
                .copied()
                .flatten()
                .map(|&text| ryo_language::NameText::from(text))
                .chain(sources.builtins.iter().copied())
                .chain(names)
                .filter(|name| {
                    let text = <&str>::from(*name);
                    !text.is_empty() && stated.insert(text)
                })
                .collect(),
        )
    }
}
