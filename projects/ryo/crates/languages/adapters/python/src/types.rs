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

/// The worker's direct relation readers, also used for already indexed files.
pub(crate) struct PythonWalk<I: ryo_language::Instruments> {
    /// Recorder for direct relation calls.
    pub(crate) instruments: I,
    /// The same syntax reader used by the relation items and format grammars.
    pub(crate) nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    /// String token projection shared with the source-based grammars.
    pub(crate) literals: <PythonSemantics as SemanticProvider<I>>::Literals,
    /// Reader for annotates.
    pub(crate) annotates: <PythonSemantics as SemanticProvider<I>>::Annotates,
    /// Reader for assigns.
    pub(crate) assigns: <PythonSemantics as SemanticProvider<I>>::Assigns,
    /// Reader for static call.
    pub(crate) static_call: <PythonSemantics as SemanticProvider<I>>::StaticCall,
    /// Reader for bytes literal.
    pub(crate) bytes_literal: <PythonSemantics as SemanticProvider<I>>::BytesLiteral,
    /// Reader for call argument.
    pub(crate) call_argument: <PythonSemantics as SemanticProvider<I>>::CallArgument,
    /// Reader for comment.
    pub(crate) comment: <PythonSemantics as SemanticProvider<I>>::Comment,
    /// Reader for decorates.
    pub(crate) decorates: <PythonSemantics as SemanticProvider<I>>::Decorates,
    /// Reader for identifier.
    pub(crate) identifier: <PythonSemantics as SemanticProvider<I>>::Identifier,
    /// Reader for interpolated string literal.
    pub(crate) interpolated_string_literal:
        <PythonSemantics as SemanticProvider<I>>::InterpolatedStringLiteral,
    /// Reader for literal properties.
    pub(crate) literal_properties: <PythonSemantics as SemanticProvider<I>>::LiteralProperties,
    /// Reader for numeric literal.
    pub(crate) numeric_literal: <PythonSemantics as SemanticProvider<I>>::NumericLiteral,
    /// Reader for parameter.
    pub(crate) parameter: <PythonSemantics as SemanticProvider<I>>::Parameter,
    /// Reader for standard library import.
    pub(crate) standard_library_import:
        <PythonSemantics as SemanticProvider<I>>::StandardLibraryImport,
    /// Reader for static import.
    pub(crate) static_import: <PythonSemantics as SemanticProvider<I>>::StaticImport,
    /// Reader for string literal.
    pub(crate) string_literal: <PythonSemantics as SemanticProvider<I>>::StringLiteral,
}

/// Static type selection for the linked provider's borrowed semantic stages.
pub(crate) trait SemanticProvider<I: ryo_language::Instruments> {
    /// Reader for annotates.
    type Annotates: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::Annotates,
        > + Send
        + Sync
        + 'static;
    /// Reader for assigns.
    type Assigns: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::Assigns,
        > + Send
        + Sync
        + 'static;
    /// Reader for static call.
    type StaticCall: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::StaticCall,
        > + Send
        + Sync
        + 'static;
    /// Reader for bytes literal.
    type BytesLiteral: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::BytesLiteral,
        > + Send
        + Sync
        + 'static;
    /// Reader for call argument.
    type CallArgument: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::CallArgument,
        > + Send
        + Sync
        + 'static;
    /// Reader for comment.
    type Comment: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::Comment,
        > + Send
        + Sync
        + 'static;
    /// Reader for decorates.
    type Decorates: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::Decorates,
        > + Send
        + Sync
        + 'static;
    /// Reader for identifier.
    type Identifier: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::Identifier,
        > + Send
        + Sync
        + 'static;
    /// Reader for interpolated string literal.
    type InterpolatedStringLiteral: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::InterpolatedStringLiteral,
        > + Send
        + Sync
        + 'static;
    /// Reader for literal properties.
    type LiteralProperties: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::LiteralProperties,
        > + Send
        + Sync
        + 'static;
    /// Reader for numeric literal.
    type NumericLiteral: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::NumericLiteral,
        > + Send
        + Sync
        + 'static;
    /// Reader for parameter.
    type Parameter: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::Parameter,
        > + Send
        + Sync
        + 'static;
    /// Reader for standard library import.
    type StandardLibraryImport: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::StandardLibraryImport,
        > + Send
        + Sync
        + 'static;
    /// Reader for static import.
    type StaticImport: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::StaticImport,
        > + Send
        + Sync
        + 'static;
    /// Reader for string literal.
    type StringLiteral: crate::domain::model_view::interface::PythonFill<
            PythonWalk<I>,
            Relation = ryo_language::StringLiteral,
        > + Send
        + Sync
        + 'static;
    /// Interpolation writer selected for the standard format grammar.
    type FStrings: crate::domain::standard_format_spec::interface::WriteFString
        + Send
        + Sync
        + 'static;
    /// One worker-selected projection for token and decoded literal consumers.
    type Literals: crate::domain::literal_facts::interface::WriteLiteralFacts
        + Clone
        + Send
        + Sync
        + 'static;
    /// Node access shared by the linked file readers.
    type Nodes: crate::domain::node::interface::NodeServicePort + Copy + Send + Sync + 'static;
    /// Builder stored on the walk and lent to file views.
    type Builder: crate::domain::model_view::interface::BuildModel<Instruments = I>;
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
