//! Measurement points and semantic stage binding of the Python language provider.
use crate::domain::language::constants::{
    IDENTITY_PY37, IDENTITY_PY38, IDENTITY_PY39, IDENTITY_PY310, IDENTITY_PY311, IDENTITY_PY312,
    IDENTITY_PY313, IDENTITY_PY314, IDENTITY_PY315, POINT_PROJECT_CONTEXT, POINT_PROJECT_MANIFEST,
    POINT_WALK_FINISHED, POINT_WALK_MODEL, POINT_WALK_SYNTAX,
};
use crate::domain::lexical_facts::types::CatalogName;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use ryo_language::author::types::ManifestName;

use crate::domain::node::interface::NodeServicePort;
use crate::domain::qualification::types::Builtin;

use crate::domain::qualification::types::{PythonMajor, PythonMinor};
use crate::domain::standard_library::types::TargetVersion;
use crate::settings::{PythonTargetVersion, Settings};
use ryo_language::Instruments;

use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::ParseConfigurationIdentity;
use std::collections::HashSet;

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

/// The worker's readers for indexed files and lazy walk views.
pub(crate) struct PythonWalk<
    I: Instruments,
    R,
    U,
    Lit: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    Y,
    Render,
> {
    /// Worker-selected grammar and field names.
    pub(crate) vocabulary: Y,
    /// Renderer shared by ordinary and lazy file callbacks.
    pub(crate) renderer: Render,
    /// Named indentation reader shared by indexed and lazy views.
    pub(crate) indentation: U,
    /// Recorder for direct relation calls.
    pub(crate) instruments: I,
    /// Syntax reader shared by relation items and format grammars.
    pub(crate) nodes: G,
    /// String token projection shared with the source-based grammars.
    pub(crate) literals: Lit,
    /// Relation readers selected during worker construction.
    pub(crate) fills: R,
}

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
#[derive(Debug)]
pub(crate) struct PythonManifests;

/// The composition root's shared model readers.
pub(crate) struct ModelLookups<I, L, N, C, D, R> {
    /// Read syntax and scope positions.
    pub(crate) lexical: L,
    /// Intern and classify names.
    pub(crate) names: N,
    /// Redirect global and nonlocal bindings.
    pub(crate) declarations: C,
    /// Read and route indexed definitions.
    pub(crate) definitions: D,
    /// Resolve individual reads and the whole-file model.
    pub(crate) resolution: R,
    /// Recorder supplied by the worker.
    pub(crate) instruments: I,
}

/// Immutable sources of Python's fixed words, in precedence order.
#[derive(Clone, Copy)]
pub(crate) struct FixedCatalog {
    /// Names written by the selected concept and relation readers.
    pub(crate) concepts: &'static [&'static [NameText<'static>]],
    /// Builtins by language version.
    pub(crate) builtins: &'static [Builtin],
    /// Attributes and module globals declared by Python.
    pub(crate) catalogs: &'static [&'static [CatalogName]],
}

impl From<FixedCatalog> for FixedNames {
    fn from(sources: FixedCatalog) -> Self {
        let mut stated = HashSet::new();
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
                .copied()
                .chain(sources.builtins.iter().map(|entry| entry.name))
                .chain(names)
                .filter(|name| {
                    let text = <&str>::from(*name);
                    !text.is_empty() && stated.insert(text)
                })
                .collect(),
        )
    }
}

/// Collaborator ports injected into the Python project use case.
pub(crate) struct ProjectPorts<C, N, F, P, M, L, S, G, A, D> {
    /// Package ownership and workspace membership.
    pub(crate) packages: A,
    /// Requirements between manifests.
    pub(crate) dependencies: D,
    /// Determines whether the request needs source links.
    pub(crate) manifests: M,
    /// Project link resolution over decoded notes.
    pub(crate) links: L,
    /// Resolves namespace memberships for grouped and per-file project requests.
    pub(crate) namespace: S,
    /// Groups declarations by manifest directory.
    pub(crate) merging: G,
    /// File classification, bound at provider construction.
    pub(crate) files: F,
    /// Looks up observed paths and supplies the corresponding receipt.
    pub(crate) project_context: P,
    /// All supported manifest file names.
    pub(crate) manifest_names: &'static [ManifestName],
    /// Module context resolver.
    pub(crate) module_context: C,
    /// Per-file note codec.
    pub(crate) notes: N,
}

/// Two projections sharing the same binding and lexical lookups.
pub(crate) struct SemanticRows<B, K> {
    /// Whole-file binding facts.
    pub(crate) bindings: B,
    /// Index-driven reads over those facts.
    pub(crate) keyed: K,
}

/// The same syntax and lexical views serve all file readers.
pub(crate) struct ReaderViews<M, G, L> {
    /// Lazily built semantic view.
    pub(crate) view: M,
    /// Node identity and traversal policy.
    pub(crate) nodes: G,
    /// Shared name and scope analysis.
    pub(crate) lexical: L,
}
/// A model builder and its shared binding passes.
pub(crate) struct BoundModel<M, L> {
    /// Build only the requested parts of each file.
    pub(crate) builder: M,
    /// Query the same declaration, definition and resolution passes.
    pub(crate) model: L,
}
/// Readers sharing constant and expression key semantics.
pub(crate) struct ExpressionReaders<C, S, T> {
    /// Exact Python value keys.
    pub(crate) constant_key: C,
    /// Structural expression classes.
    pub(crate) expression_shape: S,
    /// Type facts at expression places.
    pub(crate) expression_type: T,
}

/// Readers of standalone literals, function outcomes and interpreter names.
pub(crate) struct ScalarReaders<F, N, S> {
    /// Outcomes observed at function exits.
    pub(crate) function_terminal: F,
    /// Numeric constants decoded by Python grammar.
    pub(crate) numeric_literal: N,
    /// Import names for the selected interpreter.
    pub(crate) standard_library_import: S,
}

/// Worker roles sharing one model for eager and lazy analysis.
pub(crate) struct FileReaders<V, L, A, R> {
    /// Names interned on the registered symbol table.
    pub(crate) spelling: V,
    /// Literal policy shared with format projections.
    pub(crate) literals: L,
    /// Annotation expressions discovered by the parser.
    pub(crate) annotations: A,
    /// Typed projections for catalog operations.
    pub(crate) items: R,
}
