//! The `directive` relation of the language: every build constraint line of a file's header, `//go:build` and `// +build`, by its kind
//! and its expression, as `go/build` reads them.

use crate::domain::constraints::interface::Constraints as _;
use crate::domain::constraints::service::ConstraintsService;
use crate::domain::constraints::types::Constraint;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::syntax::service::{kind_bits, span_of};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Directive, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `directive` relation to, which reads its rows from a file's tree.
pub(crate) struct DirectiveItem;

ryo_language::fills! {
    DirectiveItem => Directive, walk(GoWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <Directive as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Token(Token::Comment))) {
            if ConstraintsService.constraint_at(&tree, at) == Constraint::Other {
                continue;
            }
            rows.write(Row {
                file: tree.file,
                span: span_of(&tree, at),
                kind: GoNamesService.directive_kind(&tree, &words, at),
                text: GoNamesService.directive_text(&tree, &words, at),
            });
        }
    }
}
