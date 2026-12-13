//! The readers of Go relation items.
use crate::domain::constraints::interface::Constraints;
use crate::domain::definitions::interface::Definitions;
use crate::domain::file_view::interface::FileView;
use crate::domain::go_names::interface::GoNames;
use crate::domain::modules::interface::Modules;
use crate::domain::roles::interface::Roles;
use crate::domain::scopes::interface::Scopes;
use crate::domain::signatures::interface::Signatures;
use crate::domain::slots::interface::Slots;
use crate::domain::specs::interface::Specs;
use ryo_language::DiagnosticRows;
/// A fill item borrows only its declared reader from the worker.
macro_rules! readers {
    ($($port:ident => $field:ident: $contract:ident),+ $(,)?) => {
        /// Typed parts supplied to the fill worker by the language root.
        pub(crate) struct FileReaders<$($port),+> {
            $(#[doc = stringify!($contract)]
            pub(crate) $field: $port,)+
        }

        readers!(@ports [$($port),+] $($port => $field: $contract),+);

        $(
            #[doc = stringify!($contract)]
            pub(crate) trait $port {
                #[doc = stringify!($contract)]
                fn $field(&self) -> &impl $contract;
            }
        )+

    };
    (@ports $params:tt $($port:ident => $field:ident: $contract:ident),+) => {
        $(readers!(@port $params $port => $field: $contract);)+
    };
    (@port [$($param:ident),+] $port:ident => $field:ident: $contract:ident) => {
        impl<$($param),+> self::$port for FileReaders<$($param),+>
        where $port: $contract {
            fn $field(&self) -> &impl $contract { &self.$field }
        }
    };
}

readers! {
    ReadViews => views: FileView,
    ReadDefinitions => definitions: Definitions,
    ReadNames => names: GoNames,
    ReadSlots => slots: Slots,
    ReadSpecs => specs: Specs,
    ReadRoles => roles: Roles,
    ReadSignatures => signatures: Signatures,
    ReadScopes => scopes: Scopes,
    ReadConstraints => constraints: Constraints,
    ReadModules => modules: Modules,
    ReadDiagnostics => diagnostics: DiagnosticRows,
}
/// Module mapping rows and node identifiers.
pub(crate) trait MappingReaders: ReadViews + ReadModules {}
impl<T: ReadViews + ReadModules> MappingReaders for T {}
/// Combined projections for views, definitions.
pub(crate) trait DefinitionReaders: ReadViews + ReadDefinitions {}
impl<T: ReadViews + ReadDefinitions> DefinitionReaders for T {}
/// Combined projections for views, names.
pub(crate) trait NameReaders: ReadViews + ReadNames {}
impl<T: ReadViews + ReadNames> NameReaders for T {}
/// Combined projections for views, constraints.
pub(crate) trait DirectiveReaders: ReadViews + ReadConstraints {}
impl<T: ReadViews + ReadConstraints> DirectiveReaders for T {}
/// Combined projections for views, names, modules.
pub(crate) trait EntryReaders: ReadViews + ReadNames + ReadModules {}
impl<T: ReadViews + ReadNames + ReadModules> EntryReaders for T {}
/// Combined projections for views, signatures.
pub(crate) trait SignatureReaders: ReadViews + ReadSignatures {}
impl<T: ReadViews + ReadSignatures> SignatureReaders for T {}
/// Combined projections for views, names, roles, signatures.
pub(crate) trait InheritanceReaders:
    ReadViews + ReadNames + ReadRoles + ReadSignatures
{
}
impl<T: ReadViews + ReadNames + ReadRoles + ReadSignatures> InheritanceReaders for T {}
/// Combined projections for views, slots.
pub(crate) trait ReferenceReaders: ReadViews + ReadSlots {}
impl<T: ReadViews + ReadSlots> ReferenceReaders for T {}
/// Combined projections for views, specs.
pub(crate) trait ResolutionReaders: ReadViews + ReadSpecs {}
impl<T: ReadViews + ReadSpecs> ResolutionReaders for T {}

/// All readers available to the dispatcher and vocabulary of the linked walk.
pub(crate) trait Relations:
    MappingReaders
    + DefinitionReaders
    + NameReaders
    + DirectiveReaders
    + EntryReaders
    + SignatureReaders
    + InheritanceReaders
    + ReferenceReaders
    + ResolutionReaders
    + ReadScopes
    + ReadDiagnostics
{
}
impl<
    T: MappingReaders
        + DefinitionReaders
        + NameReaders
        + DirectiveReaders
        + EntryReaders
        + SignatureReaders
        + InheritanceReaders
        + ReferenceReaders
        + ResolutionReaders
        + ReadScopes
        + ReadDiagnostics,
> Relations for T
{
}
