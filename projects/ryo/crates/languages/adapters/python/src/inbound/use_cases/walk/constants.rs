//! Static catalog columns declared for Python source-word screening.

use crate::domain::lexical_facts::constants::{BUILTIN_ATTRIBUTES, MODULE_GLOBALS};
use crate::domain::qualification::constants::{AMBIGUOUS, BUILTIN, BUILTINS, LOCAL, UNRESOLVED};
use crate::types::FixedCatalog;
use ryo_language::connection::concepts::vocabulary::types::DeclaredColumn;
use ryo_language::connection::concepts::vocabulary::types::SegmentSeparator;
use ryo_language::connection::concepts::vocabulary::types::Spelling;
use ryo_language::{NameRef, NameText};

/// Catalog columns whose identifier spellings are guaranteed to appear in Python's token words
/// (modulo PEP 3131 NFKC normalization on files carrying bare non-ASCII identifier tokens).
pub(super) const PYTHON_SOURCE_WORD_COLUMNS: &[DeclaredColumn] = &[
    DeclaredColumn {
        relation: NameRef::literal("identifier"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("function"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("parameter"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("defines"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("binding-event"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("binding-read"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("lookup-scope"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("resolves"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("static-import"),
        column: NameRef::literal("binding"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("qualified-name"),
        column: NameRef::literal("path"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef::literal("static-call"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef::literal("static-import"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef::literal("standard-library-import"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef::literal("decorates"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef::literal("inherits"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef::literal("reference"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
];

/// Where a name comes from, as the fillers write it: the same in every file.
const PROVENANCE: &[NameText<'static>] = &[
    NameText(BUILTIN),
    NameText(LOCAL),
    NameText(UNRESOLVED),
    NameText(AMBIGUOUS),
];

/// The texts Python's fillers write that are the same in every file: the fixed names of the run.
pub(super) const FIXED_CATALOG: FixedCatalog = {
    let concepts: &[&[NameText<'static>]] = &[
        crate::domain::token_links::constants::FIXED_NAMES,
        crate::domain::relations::collections::relations::expression_type::constants::FIXED_NAMES,
        crate::domain::expression_types::constants::FIXED_NAMES,
        crate::domain::literal_facts::constants::FIXED_NAMES,
        crate::domain::semantic_syntax::constants::FIXED_NAMES,
        crate::domain::relations::collections::relations::compiler_feature::constants::FIXED_NAMES,
        crate::domain::annotation_evaluation::constants::FIXED_NAMES,
        crate::domain::spec_facts::constants::FIXED_NAMES,
        crate::inbound::use_cases::walk::readers::format_specification::constants::FIXED_NAMES,
        crate::domain::format_syntax::constants::FIXED_NAMES,
        crate::inbound::use_cases::walk::readers::literal_expression::constants::FIXED_NAMES,
        crate::domain::literal_expression_parsing::constants::FIXED_NAMES,
        &crate::domain::format_syntax::constants::FLAG_SPELLINGS,
        crate::domain::name_facts::constants::FIXED_NAMES,
        crate::domain::terminal_flow::constants::FIXED_NAMES,
        crate::inbound::use_cases::walk::readers::brace_format::constants::FIXED_NAMES,
        crate::domain::binding_facts::constants::FIXED_NAMES,
        PROVENANCE,
        crate::domain::lexical_facts::constants::FIXED_NAMES,
    ];
    FixedCatalog {
        concepts,
        builtins: BUILTINS,
        catalogs: &[BUILTIN_ATTRIBUTES, MODULE_GLOBALS],
    }
};
