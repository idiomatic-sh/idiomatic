//! Relation descriptions and promises.

use crate::catalog::collections::relations::interface::RelationsItem as _;
use crate::catalog::types::{
    Class, Column, Folder, OptionalCapability, Provenance, Relation, RelationNotes, RelationPromise,
};
use crate::description::interface::Description;
use crate::terms::types::{Vocabulary, WordBlock};

/// Describes the catalog's provenance and language obligations.
#[derive(Clone, Copy, Debug, Default)]
pub struct DescriptionService;

/// Resolve the declared optional or baseline language capability.
macro_rules! promise {
    (optional $item:ident) => {
        RelationPromise::Optional(OptionalCapability::$item)
    };
    (baseline $item:ident) => {
        RelationPromise::Baseline
    };
}
/// Resolve the declared producer for each relation group.
macro_rules! provenance {
    (syntax) => {
        Provenance::Trees
    };
    (manifest) => {
        Provenance::Manifests
    };
    (engine) => {
        Provenance::Engine
    };
}
/// Implement metadata lookups for every declared relation.
macro_rules! description {
    ($( $group:ident { $( $item:ident $module:ident $row:ident $column:ident $capability:ident ; )* } )*) => {
        impl Description for DescriptionService {
            #[inline]
            fn class_of(&self, relation: Relation) -> Class {
                match relation { $($(Relation::$item => crate::$module::$item::CLASS,)*)* }
            }
            fn needs_notes(&self, relation: Relation) -> RelationNotes {
                let needs_notes = false $($(|| (matches!(crate::$module::$item::NOTES, RelationNotes::Needed)
                    && matches!(relation, Relation::$item)))*)*;
                if needs_notes { RelationNotes::Needed } else { RelationNotes::Unneeded }
            }
            fn folder_of(&self, relation: Relation) -> Folder {
                match relation { $($(Relation::$item => Folder::from(stringify!($module)),)*)* }
            }
            fn promise_of(&self, relation: Relation) -> RelationPromise {
                match relation { $($(Relation::$item => promise!($capability $item),)*)* }
            }
            fn provenance_of(&self, relation: Relation) -> Provenance {
                match relation { $($(Relation::$item => provenance!($group),)*)* }
            }
            fn vocabulary_of(&self, column: Column) -> Vocabulary {
                match column {
                    Column::Defines(crate::defines::DefinesColumn::Kind) => Vocabulary::Closed(WordBlock::Declaration),
                    Column::Parameter(crate::parameter::ParameterColumn::Kind) => Vocabulary::Closed(WordBlock::Parameter),
                    Column::Entry(crate::entry::EntryColumn::Kind) | Column::SequenceElement(crate::sequence_element::SequenceElementColumn::Kind) => Vocabulary::Closed(WordBlock::Value),
                    Column::Mapping(crate::mapping::MappingColumn::Kind) => Vocabulary::Closed(WordBlock::Mapping),
                    Column::PackageDependency(crate::package_dependency::PackageDependencyColumn::Kind) => Vocabulary::Closed(WordBlock::Dependency),
                    Column::PackageDependency(crate::package_dependency::PackageDependencyColumn::Origin) => Vocabulary::Closed(WordBlock::Origin),
                    _ => Vocabulary::Open,
                }
            }
        }
    };
}
each_relation!(@declared description);

/// Reverse lookup of an admitted optional capability.
#[cfg(test)]
pub(super) const fn capability_relation(capability: OptionalCapability) -> Relation {
    match capability {
        OptionalCapability::BindingEvent => Relation::BindingEvent,
        OptionalCapability::BindingRead => Relation::BindingRead,
        OptionalCapability::BindingUse => Relation::BindingUse,
        OptionalCapability::BindingResolution => Relation::BindingResolution,
        OptionalCapability::LookupScope => Relation::LookupScope,
        OptionalCapability::BindingShadow => Relation::BindingShadow,
        OptionalCapability::ImplicitSymbol => Relation::ImplicitSymbol,
        OptionalCapability::QualifiedName => Relation::QualifiedName,
        OptionalCapability::Identifier => Relation::Identifier,
        OptionalCapability::ExpressionShape => Relation::ExpressionShape,
        OptionalCapability::LiteralProperties => Relation::LiteralProperties,
        OptionalCapability::FunctionTerminal => Relation::FunctionTerminal,
        OptionalCapability::ExpressionType => Relation::ExpressionType,
        OptionalCapability::InterpolatedStringLiteral => Relation::InterpolatedStringLiteral,
        OptionalCapability::LanguageTarget => Relation::LanguageTarget,
        OptionalCapability::CompilerFeature => Relation::CompilerFeature,
        OptionalCapability::AnnotationEvaluation => Relation::AnnotationEvaluation,
        OptionalCapability::ConstantKey => Relation::ConstantKey,
        OptionalCapability::FormatParse => Relation::FormatParse,
        OptionalCapability::FormatField => Relation::FormatField,
        OptionalCapability::BraceFormatParse => Relation::BraceFormatParse,
        OptionalCapability::BraceFormatField => Relation::BraceFormatField,
        OptionalCapability::RawFormatSegment => Relation::RawFormatSegment,
        OptionalCapability::RawFormatField => Relation::RawFormatField,
        OptionalCapability::LiteralExpressionParse => Relation::LiteralExpressionParse,
        OptionalCapability::StandardLibraryImport => Relation::StandardLibraryImport,
        OptionalCapability::BytesLiteral => Relation::BytesLiteral,
        OptionalCapability::FormatSpecification => Relation::FormatSpecification,
        OptionalCapability::EmbeddedExpression => Relation::EmbeddedExpression,
        OptionalCapability::NumericLiteral => Relation::NumericLiteral,
        OptionalCapability::TokenLink => Relation::TokenLink,
        OptionalCapability::PatternParse => Relation::PatternParse,
        OptionalCapability::PatternSyntax => Relation::PatternSyntax,
        OptionalCapability::PatternChild => Relation::PatternChild,
        OptionalCapability::FlowEdge => Relation::FlowEdge,
        OptionalCapability::FlowBlock => Relation::FlowBlock,
        OptionalCapability::FlowMember => Relation::FlowMember,
        OptionalCapability::FlowStep => Relation::FlowStep,
        OptionalCapability::AttributePath => Relation::AttributePath,
        OptionalCapability::ModuleIdentity => Relation::ModuleIdentity,
        OptionalCapability::ProjectNamespaceMembership => Relation::ProjectNamespaceMembership,
        OptionalCapability::DocumentLink => Relation::DocumentLink,
        OptionalCapability::ImplBlock => Relation::ImplBlock,
        OptionalCapability::TypeBound => Relation::TypeBound,
        OptionalCapability::FilesystemLine => Relation::FilesystemLine,
    }
}

impl core::fmt::Display for crate::description::types::HostRelationName {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(self.as_ref(), f)
    }
}
