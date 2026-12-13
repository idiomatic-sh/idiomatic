//! Resolves CSS target rows through the walk's selected readers.
//! The three `TargetWriter` point names are stable identifiers used by saved replays.

use super::constants::{DOT, EMPTY_DIR, EVERY_RULE, NAMESPACE, PARENT};
use super::interface::WalkedTargets;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::{Syntax, TextBuffer, TextIndex, TextRange};
use crate::domain::nodes::interface::Nodes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::{interface::Tokens, types::Token};
use ryo_language::{
    Flag, NameText, Position, SourcePath, TargetReach, Targets, TreeRead as _, WrittenTarget,
};
use ryo_language::{ReferenceRow, StaticImportRow, StringLiteralRow, Terms};

/// Resolves stylesheet targets and writes their rows using the walk's file operations.
#[derive(Clone, Debug)]
pub(crate) struct WalkedTargetsService<V, N, U, T, E, I> {
    /// Syntax and decoded token operations.
    view: V,
    /// Selects enclosing owners and string tokens.
    nodes: N,
    /// Reads bare and functional URLs.
    tokens: U,
    /// Classifies local and external links.
    targets: T,
    /// Supplies the unknown binding for a stylesheet import.
    terms: E,
    /// Measures complete relation writes.
    instruments: I,
}

impl<
    V: FileView,
    N: Nodes<View = V>,
    U: Tokens<View = V>,
    T: Targets,
    E: Terms,
    I: ryo_language::Instruments,
> WalkedTargetsService<V, N, U, T, E, I>
{
    /// Bind the link and row readers once per provider.
    pub(crate) const fn new(
        view: V,
        nodes: N,
        tokens: U,
        targets: T,
        terms: E,
        instruments: I,
    ) -> Self {
        Self {
            view,
            nodes,
            tokens,
            targets,
            terms,
            instruments,
        }
    }
}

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

impl<
    V: FileView,
    N: Nodes<View = V>,
    U: Tokens<View = V>,
    T: Targets,
    E: Terms,
    I: ryo_language::Instruments,
> WalkedTargets for WalkedTargetsService<V, N, U, T, E, I>
{
    fn import_token(
        &self,
        syntax: &Syntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position> {
        if self.view.kind(syntax, at) != Kind::Node(Node::AtRule) {
            return None;
        }
        let keyword = self
            .view
            .children(syntax, at)
            .find(|child| self.view.kind(syntax, *child) == Kind::Token(Token::AtKeyword))?;
        self.view.decoded(syntax, keyword).map(|_| keyword)
    }

    fn reference(
        &self,
        syntax: &Syntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position> {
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
                    .find(|child| self.view.kind(syntax, *child) == Kind::Token(Token::AtKeyword))
            })
            .flatten();
        let excluded = keyword.is_some_and(|kw| {
            let written: &str = self.view.written(syntax, kw).into();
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
                        && self.view.span_at(syntax, *earlier).start
                            >= self.view.span_at(syntax, rule).start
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
        self.tokens.emit_url_rows(&syntax, |at, target| {
            if let Some(url) = self.reference(&syntax, at) {
                rows.write(ReferenceRow {
                    occurrence: self.view.node_cell(&syntax, url),
                    owner: self.view.node_cell(&syntax, self.nodes.owner(&syntax, url)),
                    target: self.view.word(words, target),
                    file: syntax.file,
                    span: self.view.span_at(&syntax, url),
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
            let Some(token) = self.import_token(&syntax, at) else {
                continue;
            };
            let Some(target) = self.view.decoded(&syntax, token) else {
                continue;
            };
            rows.write(StaticImportRow {
                occurrence: self.view.node_cell(&syntax, at),
                owner: self.view.node_cell(&syntax, self.nodes.owner(&syntax, at)),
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
        self.nodes
            .emit_owned_string_rows(&syntax, |id, rule, value| {
                rows.write(StringLiteralRow {
                    occurrence: self.view.node_cell(&syntax, id),
                    owner: self.view.node_cell(&syntax, rule),
                    value: self.view.word(words, value),
                    file: syntax.file,
                    span: self.view.span_at(&syntax, id),
                    import: self.specifier(&syntax, id, rule),
                });
            });
        self.instruments.leave(start, &[]);
    }
}
