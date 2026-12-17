//! Typed relation operations and the readers selected by the composition root.

use crate::domain::model_view::types::PythonFile;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort as Rows;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use ryo_language::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::Fill;
use ryo_language::walk::interface::WalkServicePort;

/// Declare each supported reader once for construction, dispatch and forwarding.
macro_rules! each_reader {
    ($emit:ident $(, $view:ty)?) => {
        $emit! {
            $($view;)?
            annotates: Annotates => FillBindingServicePort;
            annotation_evaluation: AnnotationEvaluation => FillBindingServicePort;
            assigns: Assigns => FillBindingServicePort;
            binding_event: BindingEvent => FillBindingServicePort;
            binding_read: BindingRead => KeyedFillBindingServicePort;
            binding_resolution: BindingResolution => FillBindingServicePort;
            binding_shadow: BindingShadow => KeyedFillBindingServicePort;
            binding_use: BindingUse => FillBindingServicePort;
            bytes_literal: BytesLiteral => FillBindingServicePort;
            call_argument: CallArgument => FillBindingServicePort;
            comment: Comment => FillBindingServicePort;
            compiler_feature: CompilerFeature => FillBindingServicePort;
            constant_key: ConstantKey => KeyedFillBindingServicePort;
            decorates: Decorates => FillBindingServicePort;
            defines: Defines => FillBindingServicePort;
            embedded_expression: EmbeddedExpression => FillBindingServicePort;
            expression_shape: ExpressionShape => KeyedFillBindingServicePort;
            expression_type: ExpressionType => KeyedFillBindingServicePort;
            function: Function => KeyedFillBindingServicePort;
            function_terminal: FunctionTerminal => FillBindingServicePort;
            identifier: Identifier => FillBindingServicePort;
            implicit_symbol: ImplicitSymbol => FillBindingServicePort;
            inherits: Inherits => KeyedFillBindingServicePort;
            interpolated_string_literal: InterpolatedStringLiteral => FillBindingServicePort;
            language_target: LanguageTarget => FillBindingServicePort;
            literal_properties: LiteralProperties => FillBindingServicePort;
            lookup_scope: LookupScope => KeyedFillBindingServicePort;
            numeric_literal: NumericLiteral => FillBindingServicePort;
            parameter: Parameter => FillBindingServicePort;
            qualified_name: QualifiedName => FillBindingServicePort;
            reference: Reference => KeyedFillBindingServicePort;
            resolves: Resolves => KeyedFillBindingServicePort;
            scope: Scope => KeyedFillBindingServicePort;
            source_location: SourceLocation => FillBindingServicePort;
            standard_library_import: StandardLibraryImport => FillBindingServicePort;
            static_call: StaticCall => FillBindingServicePort;
            static_import: StaticImport => FillBindingServicePort;
            string_literal: StringLiteral => FillBindingServicePort;
            syntax_error: SyntaxError => FillBindingServicePort;
            token_link: TokenLink => KeyedFillBindingServicePort;
        }
    };
}

/// Declare typed access to each bound reader.
macro_rules! declare_reader {
    ($( $method:ident: $relation:ident => $contract:ident; )*) => {
        $(
            /// The caller's implementation of this catalog relation.
            type $relation: for<'f> $contract<
                Instruments = I,
                Relation = ryo_language::$relation,
                File<'f> = PythonFile<'f>,
            > + Send + Sync + 'static;
            /// Borrow the reader bound to this worker.
            fn $method(&self) -> &Self::$relation;
        )*
    };
}

/// Borrow the caller's typed readers without rebuilding them for a file.
pub(crate) trait ReaderCatalogServicePort<I>: Send + Sync + 'static
where
    I: Instruments,
{
    each_reader!(declare_reader);
}

/// Bind the provider-selected implementations into a worker bundle.
macro_rules! bundle {
    ($( $method:ident: $relation:ident => $contract:ident; )*) => {
        /// The readers selected at the provider edge.
        pub(crate) struct ReaderCatalog<$($relation),*> {
            $(
                /// A reader bound to the worker's recorder.
                pub(crate) $method: $relation,
            )*
        }

        impl<I, $($relation),*> ReaderCatalogServicePort<I> for ReaderCatalog<$($relation),*>
        where
            I: Instruments,
            $(
                $relation: for<'f> $contract<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'f> = PythonFile<'f>,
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
/// Policies selected together for each worker. The catalog is transferred
/// once. Its full concrete type stays out of every dispatcher's debug name.
pub(crate) struct Readers<F, S> {
    /// Transfer ownership of the already selected relation providers.
    pub(crate) assemble: F,
    /// Host's keyed reader selection policy.
    pub(crate) selector: S,
}

        impl<I:Instruments,F,S,$($relation),*> RelationReadersServicePort<I> for Readers<F,S>
        where
            F: FnOnce()-> ReaderCatalog<$($relation),*> + Send + Sync + 'static,
            S: WalkServicePort + Send + Sync + 'static,
            $(
                $relation: for<'f> $contract<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'f> = PythonFile<'f>,
                > + Send + Sync + 'static,
            )*

        {
            type Bundle = ReaderCatalog<$($relation),*>;
            type Selector = S;
            fn assemble(self)->SelectedReaders<Self::Bundle,S> {
                SelectedReaders { readers:(self.assemble)(), selector:self.selector }
            }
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
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill
            where
                V: std::ops::DerefMut<Target = PythonFile<'f>>;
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

/// Admit one statically typed relation bundle for the worker.
pub(crate) trait RelationReadersServicePort<I: Instruments>: Send + Sync + 'static {
    /// Associated catalog keeps the provider graph out of repeated type parameters.
    type Bundle: ReaderCatalogServicePort<I>;
    /// The policy used only by readers that advertise keys.
    type Selector: WalkServicePort + Send + Sync + 'static;
    /// Move the catalog and policy into the dispatch service once.
    fn assemble(self) -> SelectedReaders<Self::Bundle, Self::Selector>;
}

/// Reader implementations and their common key policy.
pub(crate) struct SelectedReaders<B, S> {
    /// Relation workers prepared by the caller.
    pub(crate) readers: B,
    /// Policy used only for keyed calls.
    pub(crate) selector: S,
}
