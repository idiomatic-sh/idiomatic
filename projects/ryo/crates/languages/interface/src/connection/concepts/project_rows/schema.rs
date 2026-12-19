//! Catalog-derived project row layouts.
/// Defines the tagged row enum across all admitted catalog relations.
macro_rules! project_row_enum {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        /// One typed row emitted by a project reader.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum ProjectRow {
            $( $(
                #[doc = stringify!($module)]
                $variant(::ryo_relations::catalog::schema::$row),
            )* )*
        }

        /// A contiguous sequence from a single relation, stored at the row's own width.
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub(super) enum ProjectRun {
            $( $(
                #[doc = stringify!($module)]
                $variant(Vec<::ryo_relations::catalog::schema::$row>),
            )* )*
        }
    };
}

ryo_relations::each_relation!(project_row_enum);
