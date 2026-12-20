//! Typed relation operations and the readers selected by the composition root.

use crate::domain::file_view::interface::RelationScopeServicePort;
use crate::domain::file_view::types::FileParts;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Expansions;
use ryo_language::Instruments;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort as Rows;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::Fill;

/// Declare each supported reader once for construction, dispatch and forwarding.
macro_rules! each_reader {
    ($emit:ident) => {
        $emit! {
            annotates: Annotates;
            assigns: Assigns;
            attribute_path: AttributePath;
            call_argument: CallArgument;
            comment: Comment;
            decorates: Decorates;
            defines: Defines;
            expression_shape: ExpressionShape;
            function: Function;
            inherits: Inherits;
            numeric_literal: NumericLiteral;
            parameter: Parameter;
            reference: Reference;
            resolves: Resolves;
            scope: Scope;
            source_location: SourceLocation;
            static_call: StaticCall;
            static_import: StaticImport;
            string_literal: StringLiteral;
            syntax_error: SyntaxError;
            visibility: Visibility;

        }
    };
}

/// Declare the associated reader type and accessor for each relation.
macro_rules! declare_reader {
    ($( $method:ident: $relation:ident; )*) => {
        $(
            /// The caller's implementation of this catalog relation.
            type $relation: for<'f> FillBindingServicePort<
                Instruments = I,
                Relation = ryo_language::$relation,
                File<'f> = FileParts<'f>,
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

/// Store the selected readers and implement their typed accessors.
macro_rules! bundle {
    ($( $method:ident: $relation:ident; )*) => {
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
                    File<'f> = FileParts<'f>,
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

/// Declare one typed fill operation for each supported relation.
macro_rules! declare_fill {
    ($( $method:ident: $relation:ident; )*) => {
        $(
            /// Fill the requested rows for one open file.
            fn $method<'a,S>(
                &self,
                open: impl FnOnce() -> S,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill
            where
                S: RelationScopeServicePort<'a>;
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
    /// Whether this reader visits adopted macro arguments as well as source elements.
    fn includes_expansions(&self, relation: Relation) -> Expansions;

    each_reader!(declare_fill);
}
