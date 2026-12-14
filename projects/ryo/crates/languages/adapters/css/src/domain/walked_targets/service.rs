//! Implementation of `WalkedTargetsServicePort` over a walked CSS file's syntax view.

use super::constants::{DOT, EMPTY_DIR, EVERY_RULE, NAMESPACE, PARENT};
use super::interface::WalkedTargetsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{Syntax, TextBuffer, TextIndex, TextRange};
use crate::domain::nodes::service as nodes;
use crate::domain::nodes::types::{Category, Node};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::{service as tokens, types::Token};
use ryo_language::{
    Flag, NameText, Position, SourcePath, TargetReach, Targets, TreeRead as _, WrittenTarget,
};
use ryo_language::{ReferenceRow, StaticImportRow, StringLiteralRow, Terms};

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

/// A worker's parser and relation readers use the same resolution and encoding policies.
#[derive(Clone, Debug)]
pub(super) struct WalkedTargetsService<I, V, T, S> {
    /// Measures each batch of target rows.
    instruments: I,
    /// Decodes tokens and maps positions to nodes.
    view: V,
    /// Classifies external targets.
    targets: T,
    /// Supplies the unknown import binding.
    terms: S,
}

impl<I: ryo_language::Instruments, V: FileViewServicePort<I>, T, S>
    WalkedTargetsService<I, V, T, S>
{
    /// Retain the selected ports for this worker.
    pub(super) const fn new(instruments: I, view: V, targets: T, terms: S) -> Self {
        Self {
            instruments,
            view,
            targets,
            terms,
        }
    }

    /// Skip nested functions and blocks to find the enclosing declaration, rule or stylesheet.
    fn owner(&self, syntax: &Syntax<'_, I>, at: Position) -> Position {
        let mut place = self.view.parent(syntax, at);
        while let Kind::Node(node) = self.view.kind(syntax, place)
            && nodes::category(node) == Category::ComponentValue
        {
            let next = self.view.parent(syntax, place);
            if next == place {
                break;
            }
            place = next;
        }
        place
    }

    /// Find the decoded keyword of an import rule.
    fn import_token(&self, syntax: &Syntax<'_, I>, at: Position) -> Option<Position> {
        if self.view.kind(syntax, at) != Kind::Node(Node::AtRule) {
            return None;
        }
        let keyword = self
            .view
            .children(syntax, at)
            .iter()
            .copied()
            .find(|child| self.view.kind(syntax, *child) == Kind::Token(Token::AtKeyword))?;
        self.view.decoded(syntax, keyword).map(|_| keyword)
    }

    /// Exclude URLs in import and namespace rules.
    fn reference(&self, syntax: &Syntax<'_, I>, at: Position) -> Option<Position> {
        let mut place = self.view.parent(syntax, at);
        while self.view.kind(syntax, place) != Kind::Node(Node::AtRule)
            && self.view.parent(syntax, place) != place
        {
            place = self.view.parent(syntax, place);
        }
        let keyword = (self.view.kind(syntax, place) == Kind::Node(Node::AtRule))
            .then(|| {
                self.view
                    .children(syntax, place)
                    .iter()
                    .copied()
                    .find(|child| self.view.kind(syntax, *child) == Kind::Token(Token::AtKeyword))
            })
            .flatten();
        let excluded = keyword.is_some_and(|kw| {
            let written: &str = self.view.written(syntax, kw).into();
            self.import_token(syntax, place).is_some() || written.eq_ignore_ascii_case(NAMESPACE)
        });
        if excluded { None } else { Some(at) }
    }

    /// Mark the first string of an import as its specifier.
    fn specifier(&self, syntax: &Syntax<'_, I>, at: Position, rule: Position) -> Flag {
        let is_import = self.import_token(syntax, rule).is_some();
        let first = !is_import
            || !syntax
                .table
                .ids_of_kind(kind_bits(Kind::Token(Token::String)))
                .iter()
                .any(|earlier| {
                    *earlier < at
                        && self.view.span_at(syntax, *earlier).start
                            >= self.view.span_at(syntax, rule).start
                });
        if is_import && first {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

impl<I, V, T, S> WalkedTargetsServicePort<I> for WalkedTargetsService<I, V, T, S>
where
    I: ryo_language::Instruments,
    V: FileViewServicePort<I>,
    T: Targets + Send + Sync + 'static,
    S: Terms + Send + Sync + 'static,
{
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
            || self.targets.reach_of(WrittenTarget(written)) == TargetReach::Outside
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

    fn reference_rows(
        &self,
        syntax: Syntax<'_, I>,
        words: &mut ryo_language::Dictionary<I>,
        rows: &mut impl ryo_language::Rows<ReferenceRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TargetWriter.reference_rows)
            )));
        let plain = syntax.table.ids_of_kind(kind_bits(Kind::Token(Token::Url)));
        let functions = syntax
            .table
            .ids_of_kind(kind_bits(Kind::Node(Node::Function)));
        let candidates = plain.iter().chain(functions).map(|&at| {
            let token = if self.view.kind(&syntax, at) == Kind::Token(Token::Url) {
                at
            } else {
                self.view
                    .children(&syntax, at)
                    .iter()
                    .copied()
                    .find(|&child| self.view.kind(&syntax, child) == Kind::Token(Token::Function))?
            };
            let target = self.view.decoded(&syntax, token)?;
            let url = self.reference(&syntax, at)?;
            Some(ReferenceRow {
                occurrence: self.view.node_cell(&syntax, url),
                owner: self.view.node_cell(&syntax, self.owner(&syntax, url)),
                target: self.view.word(words, target),
                file: syntax.file,
                span: self.view.span_at(&syntax, url),
            })
        });
        tokens::UrlBatch::new(&self.instruments, candidates, rows).emit_url_rows();
        self.instruments.leave(start, &[]);
    }
    fn static_import_rows(
        &self,
        syntax: Syntax<'_, I>,
        words: &mut ryo_language::Dictionary<I>,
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
            let Some(token) = self.import_token(&syntax, at) else {
                continue;
            };
            let Some(target) = self.view.decoded(&syntax, token) else {
                continue;
            };
            rows.write(StaticImportRow {
                occurrence: self.view.node_cell(&syntax, at),
                owner: self.view.node_cell(&syntax, self.owner(&syntax, at)),
                binding: self.terms.unknown_symbol(EVERY_RULE),
                target: self.view.word(words, target),
                file: syntax.file,
                span: self.view.span_at(&syntax, at),
            });
        }
        self.instruments.leave(start, &[]);
    }
    fn string_literal_rows(
        &self,
        syntax: Syntax<'_, I>,
        words: &mut ryo_language::Dictionary<I>,
        rows: &mut impl ryo_language::Rows<StringLiteralRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TargetWriter.string_literal_rows)
            )));
        let selected = syntax
            .table
            .ids_of_kind(kind_bits(Kind::Token(Token::String)));
        let candidates = selected.iter().map(|&id| {
            let value = self.view.decoded(&syntax, id)?;
            let rule = self.owner(&syntax, id);
            Some(StringLiteralRow {
                occurrence: self.view.node_cell(&syntax, id),
                owner: self.view.node_cell(&syntax, rule),
                value: self.view.word(words, value),
                file: syntax.file,
                span: self.view.span_at(&syntax, id),
                import: self.specifier(&syntax, id, rule),
            })
        });
        nodes::StringBatch::new(&self.instruments, candidates, rows).emit_owned_string_rows();
        self.instruments.leave(start, &[]);
    }
}
