//! Typed relation operations and the readers selected by the composition root.

use crate::domain::file_view::types::{FileViews, MarkdownFile};
use ryo_language::{
    Coverage, Demand, Dictionary, Fill, FillItem, Instruments, Relation, RelationsItem, Rows,
};

/// Declare each supported reader once for construction, dispatch and forwarding.
macro_rules! each_reader {
    ($emit:ident) => {
        $emit! {
            comment: Comment;
            defines: Defines;
            prose: Prose;
            reference: Reference;
            scope: Scope;
            source_location: SourceLocation;
            string_literal: StringLiteral;
            syntax_error: SyntaxError;
        }
    };
}
pub(crate) use each_reader;

/// Bind one typed accessor for each reader selected by the provider.
macro_rules! declare_reader {
    ($( $method:ident: $relation:ident; )*) => {
        $(
            /// The caller's implementation of this catalog relation.
            type $relation: for<'f> FillItem<
                Instruments = I,
                Relation = ryo_language::$relation,
                File<'f> = MarkdownFile<'f, FileViews<I>, I>,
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

/// Store the selected reader implementations in a single typed bundle.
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
                $relation: for<'f> FillItem<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'f> = MarkdownFile<'f, FileViews<I>, I>,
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

/// Declare each supported operation with the row type from the catalog.
macro_rules! declare_fill {
    ($( $method:ident: $relation:ident; )*) => {
        $(
            /// Fill the requested rows for one open file.
            fn $method(
                &self,
                file: &mut MarkdownFile<'_, FileViews<I>, I>,
                words: &mut Dictionary<I>,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill;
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
