//! Dispatch each demand through the typed reader selected for this worker.

use super::interface::{FillsServicePort, RelationReadersServicePort};
use crate::domain::format_syntax::interface::FormatSyntaxServicePort;
use crate::domain::literal_expression_parsing::interface::LiteralExpressionParsingServicePort;
use crate::domain::raw_format::interface::RawFormatServicePort;
use crate::types::IndexedFile;
use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, Fill, FillDispatch as _, Instruments,
    KeyedFillDispatch as _, PointName, Relation, RelationsItem, Rows,
};

/// One provider's relation readers and worker recorder.
pub(super) struct FillsService<I, R, F, P, L> {
    /// Recorder shared with the bound readers.
    instruments: I,
    /// Reader implementations selected at the provider edge.
    readers: R,
    /// Projection for formats.
    formats: F,
    /// Projection for raw fields.
    raw_fields: P,
    /// Projection for literal parses.
    literal_parses: L,
}

impl<I, R, F, P, L> FillsService<I, R, F, P, L>
where
    I: Instruments,
{
    /// Bind the selected dependencies for all files on the worker.
    pub(super) const fn new(
        instruments: I,
        readers: R,
        formats: F,
        raw_fields: P,
        literal_parses: L,
    ) -> Self {
        Self {
            instruments,
            readers,
            formats,
            raw_fields,
            literal_parses,
        }
    }
}

/// Dispatch on each reader's declared capability without erasing its row type.
macro_rules! dispatch {
    (@call FillItem, $reader:expr, $file:expr, $words:expr, $demand:expr, $rows:expr) => {
        $reader.filled($file, $words, $demand, $rows)
    };
    (@call KeyedFillItem, $reader:expr, $file:expr, $words:expr, $demand:expr, $rows:expr) => {
        $reader.filled_keyed($file, $words, $demand, $rows)
    };
    ($( $method:ident: $relation:ident => $contract:ident; )*) => {
        $(
            fn $method<'f, V>(
                &self,
                file: impl Into<V>,
                words: &mut Dictionary<I>,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill
            where
                V: std::ops::DerefMut<Target = IndexedFile<'f, I>> {
                let start = self.instruments.enter(PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($method)
                )));
                let answer = {
                    let mut view = file.into();
                    dispatch!(@call $contract, self.readers.$method(), &mut view, words, demand, rows)
                };
                self.instruments.leave(start, &[]);
                answer
            }
        )*
    };
}

impl<I, R, F, P, L> FillsServicePort<I> for FillsService<I, R, F, P, L>
where
    I: Instruments,
    R: RelationReadersServicePort<I>,
    F: FormatSyntaxServicePort + Send + Sync + 'static,
    P: RawFormatServicePort + Send + Sync + 'static,
    L: LiteralExpressionParsingServicePort + Send + Sync + 'static,
{
    fn formats(&self) -> &impl FormatSyntaxServicePort {
        &self.formats
    }
    fn raw_fields(&self) -> &impl RawFormatServicePort {
        &self.raw_fields
    }
    fn literal_parses(&self) -> &impl LiteralExpressionParsingServicePort {
        &self.literal_parses
    }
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
