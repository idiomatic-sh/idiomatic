//! Implementation of `WalkedTargets` over a walked CSS file's syntax view.

use super::constants::{DOT, EMPTY_DIR, EVERY_RULE, NAMESPACE, PARENT};
use super::interface::WalkedTargets;
use super::types::TargetWriter;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{Syntax, TextBuffer, TextIndex, TextRange};
use crate::domain::nodes::service as nodes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::{service::emit_url_rows, types::Token};
use ryo_language::{
    Flag, NameText, Position, SourcePath, TargetReach, Targets as _, TargetsService, TreeRead as _,
    WrittenTarget,
};
use ryo_language::{ReferenceRow, StaticImportRow, StringLiteralRow, Terms as _, TermsService};

/// Read one parent category without making the grammar depend on the file reader.
fn node_at(syntax: &Syntax<'_, impl ryo_language::Instruments>, at: Position) -> Option<Node> {
    match FileViewService.kind(syntax, at) {
        Kind::Node(node) => Some(node),
        Kind::Token(_) | Kind::Extra(_) => None,
    }
}

/// Resolve one non-string target's containing rule.
fn owner(syntax: &Syntax<'_, impl ryo_language::Instruments>, at: Position) -> Position {
    nodes::owner(
        at,
        |id| FileViewService.parent(syntax, id),
        |id| node_at(syntax, id),
    )
}

/// Stateless service implementing `WalkedTargets`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WalkedTargetsService;

/// Normalizes `.` and `..` path segments of `path` into `out`, reusing `parts` with zero allocations.
fn normalize_into(path: NameText<'_>, out: &mut TextBuffer, parts: &mut Vec<TextRange>) {
    let raw: &str = path.into();
    parts.clear();
    let mut start = 0_usize;
    for seg in raw.split('/') {
        let end = start + seg.len();
        if !seg.is_empty() && seg != DOT {
            if seg == PARENT
                && parts
                    .last()
                    .and_then(|range| raw.get(range.start.0..range.end.0))
                    .is_some_and(|last| last != PARENT)
            {
                let _: Option<TextRange> = parts.pop();
            } else {
                parts.push(TextRange {
                    start: TextIndex(start),
                    end: TextIndex(end),
                });
            }
        }
        start = end + 1;
    }
    for (idx, range) in parts.iter().enumerate() {
        if idx > 0 {
            out.0.push('/');
        }
        if let Some(seg) = raw.get(range.start.0..range.end.0) {
            out.0.push_str(seg);
        }
    }
}

impl WalkedTargets for WalkedTargetsService {
    type Writer<'i, I: ryo_language::Instruments + 'i> = TargetWriter<'i, I>;
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments,
    {
        TargetWriter { instruments }
    }

    fn import_token(
        &self,
        syntax: &Syntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position> {
        if FileViewService.kind(syntax, at) != Kind::Node(Node::AtRule) {
            return None;
        }
        let keyword = FileViewService
            .children(syntax, at)
            .find(|child| FileViewService.kind(syntax, *child) == Kind::Token(Token::AtKeyword))?;
        FileViewService.decoded(syntax, keyword).map(|_| keyword)
    }

    fn reference(
        &self,
        syntax: &Syntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position> {
        let mut place = FileViewService.parent(syntax, at);
        while FileViewService.kind(syntax, place) != Kind::Node(Node::AtRule)
            && FileViewService.parent(syntax, place) != place
        {
            place = FileViewService.parent(syntax, place);
        }
        let keyword = (FileViewService.kind(syntax, place) == Kind::Node(Node::AtRule))
            .then(|| {
                FileViewService.children(syntax, place).find(|child| {
                    FileViewService.kind(syntax, *child) == Kind::Token(Token::AtKeyword)
                })
            })
            .flatten();
        let excluded = keyword.is_some_and(|kw| {
            let written: &str = FileViewService.written(syntax, kw).into();
            self.import_token(syntax, place).is_some() || written.eq_ignore_ascii_case(NAMESPACE)
        });
        if excluded { None } else { Some(at) }
    }

    fn specifier(
        &self,
        syntax: &Syntax<'_, impl ryo_language::Instruments>,
        at: Position,
        rule: Position,
    ) -> Flag {
        let is_import = self.import_token(syntax, rule).is_some();
        let first = !is_import
            || !syntax
                .table
                .ids_of_kind(kind_bits(Kind::Token(Token::String)))
                .iter()
                .any(|earlier| {
                    *earlier < at
                        && FileViewService.span_at(syntax, *earlier).start
                            >= FileViewService.span_at(syntax, rule).start
                });
        if is_import && first {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn resolve_target_into(
        &self,
        located: SourcePath<'_>,
        written: NameText<'_>,
        out: &mut TextBuffer,
        joined: &mut TextBuffer,
        parts: &mut Vec<TextRange>,
    ) {
        out.0.clear();
        let located_str: &str = located.into();
        let written_str: &str = written.into();
        if written_str.is_empty()
            || TargetsService.reach_of(WrittenTarget(written)) == TargetReach::Outside
        {
            out.0.push_str(written_str);
            return;
        }
        if written_str.starts_with('#') {
            out.0.push_str(located_str);
            out.0.push_str(written_str);
            return;
        }
        let split = written_str.find(['#', '?']).unwrap_or(written_str.len());
        let (path, rest) = written_str.split_at(split);
        if let Some(from_root) = path.strip_prefix('/') {
            normalize_into(NameText::from(from_root), out, parts);
        } else {
            let directory = located_str
                .rsplit_once('/')
                .map_or(EMPTY_DIR, |(dir, _)| dir);
            joined.0.clear();
            joined.0.push_str(directory);
            joined.0.push('/');
            joined.0.push_str(path);
            normalize_into(NameText::from(joined.0.as_str()), out, parts);
        }
        out.0.push_str(rest);
    }
}

impl<I: ryo_language::Instruments> super::interface::WriteTargets for TargetWriter<'_, I> {
    fn urls<'a>(
        &self,
        syntax: &Syntax<'a, impl ryo_language::Instruments>,
        visit: impl FnMut(Position, NameText<'a>),
    ) {
        emit_url_rows(
            &crate::domain::tokens::types::UrlBatch {
                instruments: self.instruments,
                plain: syntax.table.ids_of_kind(kind_bits(Kind::Token(Token::Url))),
                functions: syntax
                    .table
                    .ids_of_kind(kind_bits(Kind::Node(Node::Function))),
            },
            |at, token| {
                FileViewService
                    .children(syntax, at)
                    .find(|child| FileViewService.kind(syntax, *child) == Kind::Token(token))
            },
            |at| FileViewService.decoded(syntax, at),
            visit,
        );
    }

    fn string_owners<'a>(
        &self,
        syntax: &Syntax<'a, impl ryo_language::Instruments>,
        visit: impl FnMut(Position, Position, NameText<'a>),
    ) {
        nodes::emit_owned_string_rows(
            &crate::domain::nodes::types::StringBatch {
                instruments: self.instruments,
                selected: syntax
                    .table
                    .ids_of_kind(kind_bits(Kind::Token(Token::String))),
            },
            |at| FileViewService.decoded(syntax, at),
            |at| FileViewService.parent(syntax, at),
            |at| node_at(syntax, at),
            visit,
        );
    }

    fn reference_rows(
        &self,
        syntax: Syntax<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ReferenceRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TargetWriter.reference_rows)
            )));
        self.urls(&syntax, |at, target| {
            if let Some(url) = WalkedTargetsService.reference(&syntax, at) {
                rows.write(ReferenceRow {
                    occurrence: FileViewService.node_cell(&syntax, url),
                    owner: FileViewService.node_cell(&syntax, owner(&syntax, url)),
                    target: FileViewService.word(words, target),
                    file: syntax.file,
                    span: FileViewService.span_at(&syntax, url),
                });
            }
        });
        self.instruments.leave(start, &[]);
    }
    fn static_import_rows(
        &self,
        syntax: Syntax<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<StaticImportRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TargetWriter.static_import_rows)
            )));
        for &at in syntax
            .table
            .ids_of_kind(kind_bits(Kind::Node(Node::AtRule)))
        {
            let Some(token) = WalkedTargetsService.import_token(&syntax, at) else {
                continue;
            };
            let Some(target) = FileViewService.decoded(&syntax, token) else {
                continue;
            };
            rows.write(StaticImportRow {
                occurrence: FileViewService.node_cell(&syntax, at),
                owner: FileViewService.node_cell(&syntax, owner(&syntax, at)),
                binding: TermsService.unknown_symbol(EVERY_RULE),
                target: FileViewService.word(words, target),
                file: syntax.file,
                span: FileViewService.span_at(&syntax, at),
            });
        }
        self.instruments.leave(start, &[]);
    }
    fn string_literal_rows(
        &self,
        syntax: Syntax<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<StringLiteralRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TargetWriter.string_literal_rows)
            )));
        self.string_owners(&syntax, |id, rule, value| {
            rows.write(StringLiteralRow {
                occurrence: FileViewService.node_cell(&syntax, id),
                owner: FileViewService.node_cell(&syntax, rule),
                value: FileViewService.word(words, value),
                file: syntax.file,
                span: FileViewService.span_at(&syntax, id),
                import: WalkedTargetsService.specifier(&syntax, id, rule),
            });
        });
        self.instruments.leave(start, &[]);
    }
}
