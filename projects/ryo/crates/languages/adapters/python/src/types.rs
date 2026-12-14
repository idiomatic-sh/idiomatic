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
pub(crate) struct PythonWalk<I: ryo_language::Instruments, R> {
    /// Recorder for direct relation calls.
    pub(crate) instruments: I,
    /// Syntax reader shared by relation items and format grammars.
    pub(crate) nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    /// String token projection shared with the source-based grammars.
    pub(crate) literals: <PythonSemantics as SemanticProvider<I>>::Literals,
    /// Relation readers selected during worker construction.
    pub(crate) readers: R,
}

/// Static type selection for the linked provider's semantic stages.
pub(crate) trait SemanticProvider<I: ryo_language::Instruments> {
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

/// Keep the worker's heterogeneous readers together behind their fill contracts.
macro_rules! readers {
    ($( $name:ident: $relation:ident => $contract:ident; )*) => {
        /// Readers shared between direct and lazy dispatch.
        pub(crate) trait RelationReaders<I: ryo_language::Instruments>: Send + Sync + 'static {
            $(
                /// Reader selected for this relation.
                type $relation: for<'f> ryo_language::$contract<
                    Instruments = I,
                    File<'f> = IndexedFile<'f, I>,
                    Relation = ryo_language::$relation,
                >;
                /// Borrow the worker's reader.
                fn $name(&self) -> &Self::$relation;
            )*
        }

        /// Concrete storage inferred from the root's factory calls.
        pub(crate) struct BoundReaders<$($relation),*> {
            $(
                /// Reader for this relation.
                pub(crate) $name: $relation,
            )*
        }

        impl<I: ryo_language::Instruments, $($relation),*> RelationReaders<I>
            for BoundReaders<$($relation),*>
        where
            $(
                $relation: for<'f> ryo_language::$contract<
                    Instruments = I,
                    File<'f> = IndexedFile<'f, I>,
                    Relation = ryo_language::$relation,
                > + Send + Sync + 'static,
            )*
        {
            $(
                type $relation = $relation;

                fn $name(&self) -> &Self::$relation {
                    &self.$name
                }
            )*
        }
    };
}

readers! {
    annotates: Annotates => FillItem;
    annotation_evaluation: AnnotationEvaluation => FillItem;
    assigns: Assigns => FillItem;
    binding_event: BindingEvent => FillItem;
    binding_read: BindingRead => KeyedFillItem;
    binding_resolution: BindingResolution => FillItem;
    binding_shadow: BindingShadow => KeyedFillItem;
    binding_use: BindingUse => FillItem;
    bytes_literal: BytesLiteral => FillItem;
    call_argument: CallArgument => FillItem;
    comment: Comment => FillItem;
    compiler_feature: CompilerFeature => FillItem;
    constant_key: ConstantKey => KeyedFillItem;
    decorates: Decorates => FillItem;
    defines: Defines => FillItem;
    embedded_expression: EmbeddedExpression => FillItem;
    expression_shape: ExpressionShape => KeyedFillItem;
    expression_type: ExpressionType => KeyedFillItem;
    function: Function => KeyedFillItem;
    function_terminal: FunctionTerminal => FillItem;
    identifier: Identifier => FillItem;
    implicit_symbol: ImplicitSymbol => FillItem;
    inherits: Inherits => KeyedFillItem;
    interpolated_string_literal: InterpolatedStringLiteral => FillItem;
    language_target: LanguageTarget => FillItem;
    literal_properties: LiteralProperties => FillItem;
    lookup_scope: LookupScope => KeyedFillItem;
    numeric_literal: NumericLiteral => FillItem;
    parameter: Parameter => FillItem;
    qualified_name: QualifiedName => FillItem;
    reference: Reference => KeyedFillItem;
    resolves: Resolves => KeyedFillItem;
    scope: Scope => KeyedFillItem;
    source_location: SourceLocation => FillItem;
    standard_library_import: StandardLibraryImport => FillItem;
    static_call: StaticCall => FillItem;
    static_import: StaticImport => FillItem;
    string_literal: StringLiteral => FillItem;
    syntax_error: SyntaxError => FillItem;
    token_link: TokenLink => KeyedFillItem;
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
