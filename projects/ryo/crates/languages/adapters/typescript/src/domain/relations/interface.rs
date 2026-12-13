//! The typed readers selected for the worker's relation items.

use crate::domain::bindings::interface::Bindings;
use crate::domain::call_argument_reader::interface::CallArgumentReader;
use crate::domain::decorations::interface::Decorations;
use crate::domain::expression_shapes::interface::ExpressionShapes;
use crate::domain::file_view::interface::{FileView, WriteDiagnostics};
use crate::domain::imports::interface::Imports;
use crate::domain::model::interface::{IndexLines, Model};
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::patterns::interface::Patterns;
use crate::domain::prologues::interface::Prologues;
use crate::domain::resolutions::interface::Resolutions;
use crate::domain::scopes::interface::Scopes;
use crate::domain::syntax::interface::SyntaxFlags;
use crate::domain::syntax_reading::interface::{SyntaxReading, WriteNumbers};
use crate::domain::visibilities::interface::Visibilities;
use ryo_language::Flow;

/// A fill item borrows only its declared reader from the worker.
macro_rules! readers {
    ($($port:ident => $field:ident: $contract:ident),+ $(,)?) => {
        /// Typed parts supplied to the fill worker by the language root.
        pub(crate) struct RelationParts<$($port),+> {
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

        /// All reader capabilities required for TypeScript relation dispatch.
        pub(crate) trait RelationReaders: $($port +)+ Send + Sync {}
        impl<T: $($port +)+ Send + Sync> RelationReaders for T {}
    };
    (@ports $params:tt $($port:ident => $field:ident: $contract:ident),+) => {
        $(readers!(@port $params $port => $field: $contract);)+
    };
    (@port [$($param:ident),+] $port:ident => $field:ident: $contract:ident) => {
        impl<$($param),+> self::$port for RelationParts<$($param),+>
        where $port: $contract {
            fn $field(&self) -> &impl $contract { &self.$field }
        }
    };
}

readers! {
    ReadNames => names: NameFacts,
    ReadViews => views: FileView,
    ReadSyntaxFlags => flags: SyntaxFlags,
    ReadSyntax => syntax: SyntaxReading,
    ReadScopes => scopes: Scopes,
    ReadBindings => bindings: Bindings,
    ReadDecorations => decorations: Decorations,
    ReadImports => imports: Imports,
    ReadPatterns => patterns: Patterns,
    ReadPrologues => prologues: Prologues,
    ReadResolutions => resolutions: Resolutions,
    ReadVisibilities => visibilities: Visibilities,
    ReadArguments => arguments: CallArgumentReader,
    ReadShapes => shapes: ExpressionShapes,
    ReadNumbers => numbers: WriteNumbers,
    ReadDiagnostics => diagnostics: WriteDiagnostics,
    ReadFlow => flow: Flow,
    ReadModel => model: Model,
    ReadLines => lines: IndexLines,
}

/// Reader requirements for assignment rows.
pub(crate) trait AssignmentReaders: ReadNames + ReadViews + ReadScopes {}
impl<T: ReadNames + ReadViews + ReadScopes> AssignmentReaders for T {}

/// Reader requirements for binding rows.
pub(crate) trait BindingReaders:
    ReadNames + ReadViews + ReadSyntax + ReadScopes + ReadBindings
{
}
impl<T: ReadNames + ReadViews + ReadSyntax + ReadScopes + ReadBindings> BindingReaders for T {}

/// Reader requirements for binding use rows.
pub(crate) trait BindingUseReaders:
    ReadViews + ReadSyntax + ReadScopes + ReadBindings
{
}
impl<T: ReadViews + ReadSyntax + ReadScopes + ReadBindings> BindingUseReaders for T {}

/// Reader requirements for comment rows.
pub(crate) trait CommentReaders: ReadNames + ReadViews + ReadSyntaxFlags {}
impl<T: ReadNames + ReadViews + ReadSyntaxFlags> CommentReaders for T {}

/// Read the parser's language flag for the compiler feature row.
pub(crate) trait FeatureReaders: TreeReaders + ReadSyntaxFlags {}
impl<T: TreeReaders + ReadSyntaxFlags> FeatureReaders for T {}

/// Reader requirements for definition rows.
pub(crate) trait DefinitionReaders:
    ReadNames + ReadViews + ReadSyntax + ReadBindings
{
}
impl<T: ReadNames + ReadViews + ReadSyntax + ReadBindings> DefinitionReaders for T {}

/// Reader requirements for reference rows.
pub(crate) trait ReferenceReaders: ReadNames + ReadViews + ReadSyntax + ReadScopes {}
impl<T: ReadNames + ReadViews + ReadSyntax + ReadScopes> ReferenceReaders for T {}

/// Reader requirements for tree rows.
pub(crate) trait TreeReaders: ReadViews + ReadSyntax {}
impl<T: ReadViews + ReadSyntax> TreeReaders for T {}

/// Line positions and the file coordinates they describe.
pub(crate) trait LocationReaders: ReadViews + ReadModel + ReadLines {}
impl<T: ReadViews + ReadModel + ReadLines> LocationReaders for T {}

/// Vocabulary and dictionary access for edges.
pub(crate) trait EdgeReaders: ReadSyntax + ReadFlow {}
impl<T: ReadSyntax + ReadFlow> EdgeReaders for T {}

/// Step rows also need node identifiers.
pub(crate) trait StepReaders: EdgeReaders + ReadViews {}
impl<T: EdgeReaders + ReadViews> StepReaders for T {}
