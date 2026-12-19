//! Dispatch each demand through the typed reader selected for this worker.

use super::interface::{FillsServicePort, ReaderCatalogServicePort, RelationReadersServicePort};
use crate::domain::model_view::types::PythonFile;
use ryo_language::AbsenceCause;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort as Rows;
use ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort as _;
use ryo_language::connection::concepts::keyed_fill_dispatch::interface::KeyedFillDispatchServicePort as _;
use ryo_language::connection::concepts::{
    fill_binding::interface::FillBindingServicePort,
    keyed_fill_binding::interface::KeyedFillBindingServicePort,
};
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::Fill;

/// One provider's relation readers and worker recorder.
pub(super) struct FillsService<I: Instruments, R: RelationReadersServicePort<I>> {
    /// Recorder shared with the bound readers.
    instruments: I,
    /// Reader implementations selected at the provider edge.
    readers: R::Bundle,
    /// Column selector supplied by the host worker.
    selector: R::Selector,
}

impl<I, R> FillsService<I, R>
where
    I: Instruments,
    R: RelationReadersServicePort<I>,
{
    /// Bind the selected dependencies for all files on the worker.
    pub(super) fn new(instruments: I, readers: R) -> Self {
        let selected = readers.assemble();
        Self {
            instruments,
            readers: selected.readers,
            selector: selected.selector,
        }
    }
}

/// Dispatch on each reader's declared capability without erasing its row type.
macro_rules! dispatch {
    (@call FillBindingServicePort,$relation:ident, $reader:expr, $selector:expr, $file:expr, $words:expr, $demand:expr, $rows:expr) => {
        <<R::Bundle as ReaderCatalogServicePort<I>>::$relation as FillBindingServicePort>::Reader::from(($reader,$rows,())).filled($file,$words,$demand)
    };
    (@call KeyedFillBindingServicePort,$relation:ident, $reader:expr, $selector:expr, $file:expr, $words:expr, $demand:expr, $rows:expr) => {
        <<R::Bundle as ReaderCatalogServicePort<I>>::$relation as KeyedFillBindingServicePort>::KeyedReader::from(($reader,$rows,$selector)).filled_keyed($file,$words,$demand)
    };
    ($( $method:ident: $relation:ident => $contract:ident; )*) => {
        $(
            fn $method<'f, V>(
                &self,
                file: impl Into<V>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill
            where
                V: std::ops::DerefMut<Target = PythonFile<'f>> {
                let start = self.instruments.enter(PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($method)
                )));
                let answer = {
                    let mut view = file.into();
                    dispatch!(@call $contract, $relation,self.readers.$method(), &self.selector, &mut view, words, demand, rows)
                };
                self.instruments.leave(start, &[]);
                answer
            }
        )*
    };
}

impl<I, R> FillsServicePort<I> for FillsService<I, R>
where
    I: Instruments,
    R: RelationReadersServicePort<I>,
{
    fn coverage(&self, relation: Relation) -> Coverage {
        match relation {
            Relation::AnalyzedSource
            | Relation::FilePackage
            | Relation::FilesystemExecutable
            | Relation::FilesystemFile
            | Relation::FilesystemLine
            | Relation::FilesystemLineCount
            | Relation::FilesystemReadFailure
            | Relation::ManifestDiagnostic
            | Relation::ModuleIdentity
            | Relation::PackageDependency
            | Relation::ProjectNamespaceMembership
            | Relation::SourceDependency
            | Relation::WorkspaceMember => Coverage::Elsewhere,

            Relation::AttributePath
            | Relation::Directive
            | Relation::DocumentLink
            | Relation::ImplBlock
            | Relation::TypeBound
            | Relation::Visibility => Coverage::Absent(AbsenceCause::NoSuchConstruct),

            Relation::Entry | Relation::Mapping | Relation::SequenceElement => {
                Coverage::Absent(AbsenceCause::NotAKeyedDocument)
            }

            Relation::Prose => Coverage::Absent(AbsenceCause::NotADocument),

            Relation::FlowBlock
            | Relation::FlowEdge
            | Relation::FlowMember
            | Relation::FlowStep
            | Relation::PatternChild
            | Relation::PatternParse
            | Relation::PatternSyntax => Coverage::Absent(AbsenceCause::NotYetRead),

            Relation::Annotates
            | Relation::AnnotationEvaluation
            | Relation::Assigns
            | Relation::BindingEvent
            | Relation::BindingRead
            | Relation::BindingResolution
            | Relation::BindingShadow
            | Relation::BindingUse
            | Relation::BraceFormatField
            | Relation::BraceFormatParse
            | Relation::BytesLiteral
            | Relation::CallArgument
            | Relation::Comment
            | Relation::CompilerFeature
            | Relation::ConstantKey
            | Relation::Decorates
            | Relation::Defines
            | Relation::EmbeddedExpression
            | Relation::ExpressionShape
            | Relation::ExpressionType
            | Relation::FormatField
            | Relation::FormatParse
            | Relation::FormatSpecification
            | Relation::Function
            | Relation::FunctionTerminal
            | Relation::Identifier
            | Relation::ImplicitSymbol
            | Relation::Inherits
            | Relation::InterpolatedStringLiteral
            | Relation::LanguageTarget
            | Relation::LiteralExpressionParse
            | Relation::LiteralProperties
            | Relation::LookupScope
            | Relation::NumericLiteral
            | Relation::Parameter
            | Relation::QualifiedName
            | Relation::RawFormatField
            | Relation::RawFormatSegment
            | Relation::Reference
            | Relation::Resolves
            | Relation::Scope
            | Relation::SemanticChild
            | Relation::SemanticSyntax
            | Relation::SourceLocation
            | Relation::StandardLibraryImport
            | Relation::StaticCall
            | Relation::StaticImport
            | Relation::StringLiteral
            | Relation::SyntaxChild
            | Relation::SyntaxError
            | Relation::SyntaxTree
            | Relation::TokenLink => Coverage::Answers,
        }
    }

    each_reader!(dispatch);
}
