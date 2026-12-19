//! For each read or deletion of a name, the namespaces in which the name is looked up, nearest first.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::LookupScope;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = LookupScope;
}

/// Declare the reusable static lookup-path fact.
#[macro_export]
#[doc(hidden)]
macro_rules! lookup_scope {
    (@marker) => {
        /// For each read or deletion of a name, the namespaces in which the name is looked up, nearest first: an optional relation,
        /// which a language promises or says it does not read.
        ///
        /// # Examples
        ///
        /// ```
        /// use ryo_relations::{
        ///     cells::interface::RelationsItem,
        ///     catalog::schema::LookupScope,
        ///     catalog::interface::CatalogServicePort,
        ///     catalog::types::{OptionalCapability, RelationPromise},
        ///     description::interface::DescriptionServicePort,
        /// };
        ///
        /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/factory.rs")); }
        /// let catalog = composition::catalog(instrumentation::Off);
        /// let description = catalog.description();
        /// assert_eq!(description.promise_of(LookupScope::RELATION), RelationPromise::Optional(OptionalCapability::LookupScope));
        /// ```
        ///
        /// ```
        /// use ryo_relations::{
        ///     catalog::interface::CatalogServicePort,
        ///     catalog::types::{Relation, RelationLookup},
        /// };
        ///
        /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/factory.rs")); }
        /// let catalog = composition::catalog(instrumentation::Off);
        /// assert_eq!(catalog.relation_named("lookup-scope".into()), RelationLookup::Found(Relation::LookupScope));
        /// ```
        ///
        /// ```
        /// use ryo_relations::{
        ///     cells::interface::RelationsItem,
        ///     catalog::schema::LookupScopeColumn,
        ///     catalog::interface::CatalogServicePort,
        ///     catalog::types::Column,
        /// };
        ///
        /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/factory.rs")); }
        /// let catalog = composition::catalog(instrumentation::Off);
        /// assert_eq!(catalog.column_name(Column::LookupScope(LookupScopeColumn::Depth)), "depth".into());
        /// ```
        #[derive(Clone, Copy, Debug)]
        pub struct LookupScope;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
        item LookupScope,
        row { /// One namespace on one reference's lookup path.
        LookupScopeRow },
        column { /// Public fact columns.
        LookupScopeColumn },
        expected { /// Independently specified lookup path.
        LookupScopeExpectedRow },
        class Code,
        scope File,
        notes Unneeded,
        form Filled(Many(Reference)),
        size PerElement,
        keys [Reference],
        columns {
        /// Read or deletion occurrence (a binding-event of kind read or delete).
        reference Reference: NodeId => Node;
        /// The name read or deleted.
        name Name: Symbol => Symbol;
        /// A namespace on the path: binding-event.scope of the events it holds; a type parameter's defines id for its scope.
        scope Scope: NodeId => Node;
        /// 0 for the first namespace on the path; namespaces sharing a step share a depth.
        depth Depth: Integer => Number;
        /// Value, type or deletion context of the reference.
        context Context: Symbol => Symbol;
        /// Source file defining these identities.
        file File: FileId => File;
        /// Reference extent.
        span Span: ByteSpan => Span;
        }
        }
    };
}
