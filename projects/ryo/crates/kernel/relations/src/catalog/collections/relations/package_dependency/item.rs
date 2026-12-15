//! The `package_dependency` relation: one row for each dependency a package declares.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::PackageDependency;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = PackageDependency;
}

/// The declaration of `package_dependency`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! package_dependency {
    (@marker) => {
        /// `package_dependency`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct PackageDependency;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item PackageDependency,
            row {
                /// One row of `package_dependency`.
                PackageDependencyRow
            },
            column {
                /// The columns of `package_dependency`.
                PackageDependencyColumn
            },
            expected {
                /// One row of `package_dependency` as a fixture states it.
                PackageDependencyExpectedRow
            },
            class Manifest,
            scope Project,
            notes Unneeded,
            form Filled(Whole),
            size PerElement,
            keys [],
            columns {
                /// The package that depends: its manifest.
                source Source: FileId => File;
                /// The package it depends on: its manifest, when the repository holds it; `NO_FILE`, shown empty, when it does not (a package
                /// from a registry, a git repository, an archive or a directory outside the repository).
                target Target: FileId => File;
                /// The name the dependency is bound to.
                binding Binding: Symbol => Symbol;
                /// The name of the package depended on.
                package Package: Symbol => Symbol;
                /// How it is depended on.
                kind Kind: DependencyKind => Symbol($crate::terms::types::Symbol::from);
                /// What must hold for the dependency to apply, empty when nothing. Source text: a platform expression as the manifest writes it.
                condition Condition: Symbol => Symbol;
                /// Whether it is needed only when asked for.
                optional Optional: Optionality => Flag(optionality_flag);
                /// Where the manifest says the package comes from: `registry`, `path`, `git`, `url` or `workspace`.
                origin Origin: DependencyOrigin => Symbol($crate::terms::types::Symbol::from);
                /// The version requirement as the manifest writes it, empty when it writes none (a dependency on a path or a git revision alone,
                /// or a name with no version).
                /// written, operators included.
                requirement Requirement: Symbol => Symbol;
                /// Whether the requirement admits one version only: a resolver that honours it installs that version or fails. Raised for an
                /// exact pin in the ecosystem’s own grammar; lowered for a range, wildcard, minimum, or absent requirement.
                exact Exact: Flag => Flag;
                /// The branch of a git repository the dependency follows, empty when it names none. Source text: as the manifest writes it.
                branch Branch: Symbol => Symbol;
                /// The tag of a git repository the dependency is taken at, empty when it names none. Source text: as the manifest writes it.
                tag Tag: Symbol => Symbol;
                /// A revision of a git repository the dependency is taken at, not said to be a branch or a tag, empty when it names none. Source
                /// text: the revision spelling in the original manifest.
                revision Revision: Symbol => Symbol;
                /// The versions of the interpreter the dependency applies under, empty when it writes none. Source text: the interpreter's
                /// requirement, as written.
                interpreter Interpreter: Symbol => Symbol;
                /// The shared table the requirement is taken from instead of being written, empty when it is written. Source text: `catalog:`,
                /// `catalog:<name>`, `workspace = true`, as the manifest spells it.
                catalog Catalog: Symbol => Symbol;
                /// What the manifest puts in the place of the package depended on, empty when nothing.
                replacement Replacement: Symbol => Symbol;
            }
        }
    };
}
