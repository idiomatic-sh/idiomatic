//! Fixed constants for the zero-copy `ra_ap_syntax` tree adapter.

use ra_ap_syntax::SyntaxKind;

/// Leading UTF-8 BOM preserved on the root `SOURCE_FILE` span.
pub(super) const BOM: &str = "\u{feff}";

/// Raw identifier prefix stripped when normalizing attribute paths.
pub(super) const RAW_PREFIX: &str = "r#";

/// Productions that carry an operator tag token.
pub(super) const OPERATOR_PARENTS: &[SyntaxKind] = &[
    SyntaxKind::BIN_EXPR,
    SyntaxKind::PREFIX_EXPR,
    SyntaxKind::RANGE_EXPR,
    SyntaxKind::RANGE_PAT,
];

/// Productions whose direct children depend on a separator token or closing position.
pub(super) const CONTEXTUAL_CHILDREN: &[SyntaxKind] = &[
    SyntaxKind::IF_EXPR,
    SyntaxKind::IMPL,
    SyntaxKind::RANGE_EXPR,
    SyntaxKind::RANGE_PAT,
    SyntaxKind::WHILE_EXPR,
    SyntaxKind::FOR_EXPR,
    SyntaxKind::STMT_LIST,
];
