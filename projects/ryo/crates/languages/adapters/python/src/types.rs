//! Measurement points and semantic stage binding of the Python language provider.

use crate::domain::language::constants::{
    POINT_PROJECT_CONTEXT, POINT_PROJECT_MANIFEST, POINT_WALK_FINISHED, POINT_WALK_MODEL,
    POINT_WALK_SYNTAX,
};
use ryo_language::PointName;

/// Measurement points emitted by the Python language provider during file walks and project reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PythonPoint {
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

/// Static type selection for the linked provider's borrowed semantic stages.
pub(crate) trait SemanticProvider<I: ryo_language::Instruments> {
    /// Raw field pass bound to the per-file lending stream and the worker's instruments.
    type RawFields<'i, S: crate::domain::raw_format::interface::SegmentStream>: crate::domain::raw_format::interface::WriteRawFields<'i, I, S> where I: 'i;
    /// Bound evaluations pass.
    type AnnotationEvaluation: crate::domain::annotation_evaluation::interface::AnnotationEvaluation
        + Send
        + Sync
        + 'static;
    /// Native path recognition and manifest classification.
    type Language: crate::domain::language::interface::Language + Send + Sync + 'static;
    /// Bound shapes pass.
    type ShapeFacts: crate::domain::shape_facts::interface::ShapeFacts + Send + Sync + 'static;
    /// Bound keys pass.
    type KeyFacts: crate::domain::key_facts::interface::KeyFacts + Send + Sync + 'static;
    /// Bound types pass.
    type TypeFacts: crate::domain::type_facts::interface::TypeFacts + Send + Sync + 'static;
    /// Bound terminals pass.
    type TerminalFacts: crate::domain::terminal_facts::interface::TerminalFacts
        + Send
        + Sync
        + 'static;
    /// Project syntax rows for relation items.
    type Nodes: crate::domain::node::interface::SemanticNodes
        + crate::domain::node::interface::NodeLookup
        + crate::domain::node::interface::NodeRows
        + crate::domain::node::interface::NodeWords
        + crate::domain::node::interface::IndexNodes
        + crate::domain::node::interface::NodeIdentity
        + crate::domain::node::interface::NodePositions
        + Send
        + Sync
        + 'static;
    /// Read expression children using the provider's category policy.
    type Children: crate::domain::node_categories::interface::NodeCategories + Send + Sync + 'static;
    /// Fixed relation labels.
    type Names: crate::domain::model_names::interface::ModelNames + Send + Sync + 'static;
    /// Unknown syntax values.
    type Unresolved: crate::domain::unresolved_names::interface::UnresolvedNames
        + Send
        + Sync
        + 'static;
    /// Lexical tree navigation.
    type Lexical: crate::domain::model_lexical::interface::ModelLexical + Send + Sync + 'static;
    /// Project expression shapes.
    type ExpressionShapes: crate::domain::expression_shapes::interface::ExpressionShapes
        + Send
        + Sync
        + 'static;
    /// Project expression types.
    type ExpressionTypes: crate::domain::expression_types::interface::ExpressionTypes
        + Send
        + Sync
        + 'static;
    /// Project name facts.
    type NameFacts: crate::domain::name_facts::interface::NameFacts + Send + Sync + 'static;
    /// Project standard library.
    type StandardLibrary: crate::domain::standard_library::interface::StandardLibrary
        + Send
        + Sync
        + 'static;
    /// Build the typed index once per file.
    type Indexer: crate::domain::node::interface::IndexAst + Send + Sync + 'static;
    /// File identifier projection.
    type Identifiers: crate::domain::node::interface::WriteNode + Send + Sync + 'static;
    /// Token layout and pairing.
    type Layout: crate::domain::layout_facts::interface::LayoutFacts + Send + Sync + 'static;
    /// Columnar indentation projection.
    type Indentation: crate::domain::indent_region::interface::IndentRegion + Send + Sync + 'static;
    /// Format specification projection.
    type FormatSpec: crate::domain::standard_format_spec::interface::StandardFormatSpec
        + Send
        + Sync
        + 'static;
    /// Worker for numeric literals.
    type Numbers: crate::domain::numeric_literals::interface::NumericLiterals
        + Send
        + Sync
        + 'static;
    /// Bound literals pass.
    type LiteralFacts: crate::domain::literal_facts::interface::LiteralFacts + Send + Sync + 'static;
    /// Passes selected at the provider root for this recording kit.
    type Passes;
    /// Builder stored on the walk and lent to file views.
    type Builder: crate::domain::model_view::interface::ModelView<Instruments = I>;
}

/// Python provider's linked pass selection.
pub(crate) struct PythonSemantics;
