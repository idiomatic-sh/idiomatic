//! Dispatch each demand through the typed reader selected for this worker.
use super::interface::{FillsServicePort, RelationReadersServicePort};
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::AbsenceCause;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort as _;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::Fill;

/// One provider's relation readers and worker recorder.
pub(super) struct FillsService<I, R> {
    /// Recorder shared with the bound readers.
    instruments: I,
    /// Reader implementations selected at the provider edge.
    readers: R,
}

impl<I, R> FillsService<I, R>
where
    I: Instruments,
{
    /// Bind the selected dependencies for all files on the worker.
    pub(super) const fn new(instruments: I, readers: R) -> Self {
        Self {
            instruments,
            readers,
        }
    }
}

/// Read using the selected worker and its recorder.
macro_rules! dispatch {
    ($( $method:ident: $relation:ident => $with:ident; )*) => {
        $(
            fn $method(
                &self,
                file: &mut TypeScriptFile<'_>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl RowsServicePort<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                let start = self.instruments.enter(PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($method)
                )));
                let mut bound = <R::$relation as FillBindingServicePort>::Reader::from((
                    self.readers.$method(),
                    rows,
                    (),
                ));
                let answer = bound.filled(file, words, demand);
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

            Relation::Annotates
            | Relation::Assigns
            | Relation::BindingRead
            | Relation::BindingUse
            | Relation::CallArgument
            | Relation::Comment
            | Relation::CompilerFeature
            | Relation::Decorates
            | Relation::Defines
            | Relation::Directive
            | Relation::ExpressionShape
            | Relation::FlowBlock
            | Relation::FlowEdge
            | Relation::FlowMember
            | Relation::FlowStep
            | Relation::Function
            | Relation::Inherits
            | Relation::NumericLiteral
            | Relation::Parameter
            | Relation::PatternChild
            | Relation::PatternParse
            | Relation::PatternSyntax
            | Relation::Reference
            | Relation::Resolves
            | Relation::Scope
            | Relation::SemanticChild
            | Relation::SemanticSyntax
            | Relation::SourceLocation
            | Relation::StaticCall
            | Relation::StaticImport
            | Relation::StringLiteral
            | Relation::SyntaxChild
            | Relation::SyntaxError
            | Relation::SyntaxTree
            | Relation::Visibility => Coverage::Answers,

            Relation::AnnotationEvaluation | Relation::AttributePath => {
                Coverage::Absent(AbsenceCause::NoSuchConstruct)
            }

            Relation::Entry | Relation::Mapping | Relation::SequenceElement => {
                Coverage::Absent(AbsenceCause::NotAKeyedDocument)
            }

            Relation::Prose => Coverage::Absent(AbsenceCause::NotADocument),

            Relation::BindingEvent
            | Relation::BindingResolution
            | Relation::BindingShadow
            | Relation::BraceFormatField
            | Relation::BraceFormatParse
            | Relation::BytesLiteral
            | Relation::ConstantKey
            | Relation::DocumentLink
            | Relation::EmbeddedExpression
            | Relation::ExpressionType
            | Relation::FormatField
            | Relation::FormatParse
            | Relation::FormatSpecification
            | Relation::FunctionTerminal
            | Relation::Identifier
            | Relation::ImplBlock
            | Relation::ImplicitSymbol
            | Relation::InterpolatedStringLiteral
            | Relation::LanguageTarget
            | Relation::LiteralExpressionParse
            | Relation::LiteralProperties
            | Relation::LookupScope
            | Relation::QualifiedName
            | Relation::RawFormatField
            | Relation::RawFormatSegment
            | Relation::StandardLibraryImport
            | Relation::TokenLink
            | Relation::TypeBound => Coverage::Absent(AbsenceCause::NotYetRead),
        }
    }

    each_reader!(dispatch);
}
