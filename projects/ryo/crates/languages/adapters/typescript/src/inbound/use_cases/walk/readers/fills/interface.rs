//! Typed relation operations and the readers selected by the composition root.

use crate::domain::file_view::types::{TypeScriptFile, TypeScriptWalkFile};
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::{
    Coverage, Demand, Dictionary, Fill, FillItem, Instruments, Relation, RelationsItem, Rows,
};

/// Declare each supported reader once for construction, dispatch and forwarding.
macro_rules! each_reader {
    ($emit:ident) => {
        $emit! {
            comment: Comment => TypeScriptWalkFile::with_syntax_only;
            numeric_literal: NumericLiteral => TypeScriptWalkFile::with_syntax_only;
            string_literal: StringLiteral => TypeScriptWalkFile::with_syntax_only;
            parameter: Parameter => TypeScriptWalkFile::with_syntax_only;
            call_argument: CallArgument => TypeScriptWalkFile::with_syntax_only;
            function: Function => TypeScriptWalkFile::with_syntax_only;
            compiler_feature: CompilerFeature => TypeScriptWalkFile::with_syntax_only;
            decorates: Decorates => TypeScriptWalkFile::with_syntax_only;
            static_import: StaticImport => TypeScriptWalkFile::with_syntax_only;
            defines: Defines => TypeScriptWalkFile::with_syntax_only;
            reference: Reference => TypeScriptWalkFile::with_syntax_only;
            scope: Scope => TypeScriptWalkFile::with_syntax_only;
            annotates: Annotates => TypeScriptWalkFile::with_syntax_only;
            assigns: Assigns => TypeScriptWalkFile::with_syntax_only;
            directive: Directive => TypeScriptWalkFile::with_syntax_only;
            static_call: StaticCall => TypeScriptWalkFile::with_syntax_only;
            visibility: Visibility => TypeScriptWalkFile::with_syntax_only;
            inherits: Inherits => TypeScriptWalkFile::with_syntax_only;
            expression_shape: ExpressionShape => TypeScriptWalkFile::with_syntax_only;
            resolves: Resolves => TypeScriptWalkFile::with_semantics;
            binding_read: BindingRead => TypeScriptWalkFile::with_semantics;
            binding_use: BindingUse => TypeScriptWalkFile::with_semantics;
            syntax_error: SyntaxError => TypeScriptWalkFile::with_semantics;
            flow_block: FlowBlock => TypeScriptWalkFile::with_flow_graph;
            flow_edge: FlowEdge => TypeScriptWalkFile::with_flow_graph;
            flow_member: FlowMember => TypeScriptWalkFile::with_flow_nodes;
            flow_step: FlowStep => TypeScriptWalkFile::with_flow_nodes;
            pattern_syntax: PatternSyntax => TypeScriptWalkFile::with_patterns;
            pattern_child: PatternChild => TypeScriptWalkFile::with_patterns;
            pattern_parse: PatternParse => TypeScriptWalkFile::with_patterns;
            source_location: SourceLocation => TypeScriptWalkFile::with_source_location;
        }
    };
}
pub(crate) use each_reader;

/// Expose each typed reader on the selected bundle.
macro_rules! declare_reader {
    ($( $method:ident: $relation:ident => $with:path; )*) => {
        $(
            /// The caller's implementation of this catalog relation.
            type $relation: for<'f> FillItem<
                Instruments = I,
                Relation = ryo_language::$relation,
                File<'f> = TypeScriptFile<'f, I>,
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
                $relation: for<'f> FillItem<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'f> = TypeScriptFile<'f, I>,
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
                file: &mut TypeScriptWalkFile<'_, S, S::Scratch, N, I>,
                words: &mut Dictionary<I>,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill where S: SyntaxOutboundPort<I>;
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
