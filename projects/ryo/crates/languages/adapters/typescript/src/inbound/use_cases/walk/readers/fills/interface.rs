//! Typed relation operations and the readers selected by the composition root.

use crate::domain::file_view::types::{TypeScriptFile, TypeScriptWalkFile};
use crate::domain::syntax::types::Stretch;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort;
use ryo_language::author::types::{ByteSlice, SourcePath};
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::Fill;
use ryo_language::connection::types::Recognition;
/// Declare each supported reader once for construction, dispatch and forwarding.
macro_rules! each_reader {
    ($emit:ident) => {
        $emit! {
            comment: Comment => TypeScriptFile::from;
            numeric_literal: NumericLiteral => TypeScriptFile::from;
            string_literal: StringLiteral => TypeScriptFile::from;
            parameter: Parameter => TypeScriptFile::from;
            call_argument: CallArgument => TypeScriptFile::from;
            function: Function => TypeScriptFile::from;
            compiler_feature: CompilerFeature => TypeScriptFile::from;
            decorates: Decorates => TypeScriptFile::from;
            static_import: StaticImport => TypeScriptFile::from;
            defines: Defines => TypeScriptFile::from;
            reference: Reference => TypeScriptFile::from;
            scope: Scope => TypeScriptFile::from;
            annotates: Annotates => TypeScriptFile::from;
            assigns: Assigns => TypeScriptFile::from;
            directive: Directive => TypeScriptFile::from;
            static_call: StaticCall => TypeScriptFile::from;
            visibility: Visibility => TypeScriptFile::from;
            inherits: Inherits => TypeScriptFile::from;
            expression_shape: ExpressionShape => TypeScriptFile::from;
            resolves: Resolves => TypeScriptWalkFile::semantics_view;
            binding_read: BindingRead => TypeScriptWalkFile::semantics_view;
            binding_use: BindingUse => TypeScriptWalkFile::semantics_view;
            syntax_error: SyntaxError => TypeScriptWalkFile::semantics_view;
            flow_block: FlowBlock => TypeScriptWalkFile::flow_graph_view;
            flow_edge: FlowEdge => TypeScriptWalkFile::flow_graph_view;
            flow_member: FlowMember => TypeScriptWalkFile::flow_nodes_view;
            flow_step: FlowStep => TypeScriptWalkFile::flow_nodes_view;
            pattern_syntax: PatternSyntax => TypeScriptWalkFile::patterns_view;
            pattern_child: PatternChild => TypeScriptWalkFile::patterns_view;
            pattern_parse: PatternParse => TypeScriptWalkFile::patterns_view;
            source_location: SourceLocation => TypeScriptWalkFile::source_location_view;
        }
    };
}

/// Expose each typed reader on the selected bundle.
macro_rules! declare_reader {
    ($( $method:ident: $relation:ident => $with:path; )*) => {
        $(
            /// The caller's implementation of this catalog relation.
            type $relation: for<'f> FillBindingServicePort<
                Instruments = I,
                Relation = ryo_language::$relation,
                File<'f> = TypeScriptFile<'f>,
            > + Send + Sync + 'static;
            /// Borrow the reader bound to this worker.
            fn $method(&self) -> &Self::$relation;
        )*
    };
}

/// Borrow the caller's typed readers without rebuilding them for a file.
pub(crate) trait RelationReadersServicePort<I>: Send + Sync + 'static
where
    I: Instruments,
{
    each_reader!(declare_reader);
}

/// Store the selected reader for each relation.
macro_rules! bundle {
    ($( $method:ident: $relation:ident => $with:path; )*) => {
        /// The readers selected at the provider edge.
        pub(crate) struct Readers<$($relation),*> {
            $(
                /// A reader bound to the worker's recorder.
                pub(crate) $method: $relation,
            )*
        }

        impl<I, $($relation),*> RelationReadersServicePort<I> for Readers<$($relation),*>
        where
            I: Instruments,
            $(
                $relation: for<'f> FillBindingServicePort<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'f> = TypeScriptFile<'f>,
                > + Send + Sync + 'static,
            )*
        {
            $(
                type $relation = $relation;
                fn $method(&self) -> &Self::$relation {
                    &self.$method
                }
            )*
        }
    };
}

each_reader!(bundle);

/// Declare the operations supported by this provider.
macro_rules! declare_fill {
    ($( $method:ident: $relation:ident => $with:path; )*) => {
        $(
            /// Fill the requested rows for one open file.
            fn $method<S, N>(
                &self,
                file: &mut TypeScriptWalkFile<'_, S, S::Projection, N>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl RowsServicePort<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill where S: SyntaxOutboundPort;
        )*
    };
}

/// The worker delegates coverage and supported fills to this service.
pub(crate) trait FillsServicePort<I>: Send + Sync + 'static
where
    I: Instruments,
{
    /// Describe the provider's support for this relation.
    fn coverage(&self, relation: Relation) -> Coverage;

    each_reader!(declare_fill);
}

/// Static dispatch over the language's embedded-script host adapters (such as `.vue` and `.svelte`).
pub(crate) trait EmbeddedReadersServicePort: Send + Sync + 'static {
    /// Whether any embedded adapter claims `path`.
    fn claims(&self, path: SourcePath<'_>) -> Recognition;

    /// Replace the worker's ranges and report whether a host adapter claimed the file.
    fn stretches(
        &self,
        path: SourcePath<'_>,
        source: ByteSlice<'_>,
        out: &mut Vec<Stretch>,
    ) -> Recognition;
}

/// Symbol policies shared by the selected relation readers.
pub(crate) struct ReaderVocabulary<F, T> {
    /// Maps graph edge and step kinds to their spellings.
    pub flow_words: F,
    /// Maps well-known and unknown terms to their symbols.
    pub terms: T,
}
