//! Typed relation operations and the readers selected by the composition root.

use crate::domain::format_syntax::interface::FormatSyntaxServicePort;
use crate::domain::literal_expression_parsing::interface::LiteralExpressionParsingServicePort;
use crate::domain::raw_format::interface::RawFormatServicePort;
use crate::types::IndexedFile;
use ryo_language::{
    Coverage, Demand, Dictionary, Fill, Instruments, Relation, RelationsItem, Rows,
};

/// Declare each supported reader once for construction, dispatch and forwarding.
macro_rules! each_reader {
    ($emit:ident $(, $view:ty)?) => {
        $emit! {
            $($view;)?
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
    };
}

/// Declare typed access to each bound reader.
macro_rules! declare_reader {
    ($( $method:ident: $relation:ident => $contract:ident; )*) => {
        $(
            /// The caller's implementation of this catalog relation.
            type $relation: for<'f> ryo_language::$contract<
                Instruments = I,
                Relation = ryo_language::$relation,
                File<'f> = IndexedFile<'f, I>,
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

/// Bind the provider-selected implementations into a worker bundle.
macro_rules! bundle {
    ($( $method:ident: $relation:ident => $contract:ident; )*) => {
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
                $relation: for<'f> ryo_language::$contract<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'f> = IndexedFile<'f, I>,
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

/// Declare one operation per relation, preserving its row type.
macro_rules! declare_fill {
    ($( $method:ident: $relation:ident => $contract:ident; )*) => {
        $(
            /// Fill the requested rows for one open file.
            fn $method<'f, V>(
                &self,
                file: impl Into<V>,
                words: &mut Dictionary<I>,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill
            where
                V: std::ops::DerefMut<Target = IndexedFile<'f, I>>;
        )*
    };
}

/// The worker delegates coverage and supported fills to this service.
pub(crate) trait FillsServicePort<I>: Send + Sync + 'static
where
    I: Instruments,
{
    /// Return the worker projection for formats.
    fn formats(&self) -> &impl FormatSyntaxServicePort;
    /// Return the worker projection for raw fields.
    fn raw_fields(&self) -> &impl RawFormatServicePort;
    /// Return the worker projection for literal parses.
    fn literal_parses(&self) -> &impl LiteralExpressionParsingServicePort;
    /// Describe the provider's support for this relation.
    fn coverage(&self, relation: Relation) -> Coverage;

    each_reader!(declare_fill);
}
