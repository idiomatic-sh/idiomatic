//! Implementation of `WalkedTargetsServicePort` over a walked CSS file's syntax view.
use super::constants::{DOT, EMPTY_DIR, EVERY_RULE, NAMESPACE, PARENT};
use super::interface::WalkedTargetsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{
    DecodedToken, Syntax, TextBuffer, TextIndex, TextRange, TextRanges,
};
use crate::domain::nodes::interface::NodesServicePort;
use crate::domain::nodes::types::{Category, Node, StringRowCandidate};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::interface::TokensServicePort;
use crate::domain::tokens::types::{Token, UrlRowCandidate};
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::ReferenceRow;
use ryo_language::StaticImportRow;
use ryo_language::StringLiteralRow;
use ryo_language::Symbol;
use ryo_language::UnknownReason;
use ryo_language::author::concepts::targets::interface::TargetsServicePort as Targets;
use ryo_language::author::concepts::targets::types::TargetReach;
use ryo_language::author::concepts::targets::types::WrittenTarget;
use ryo_language::author::types::SourcePath;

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
pub(super) struct WalkedTargetsService<I, V, T, S, N, U> {
    /// Measures each pull of the target row streams.
    instruments: I,
    /// Matches token pairs and streams decoded URLs.
    tokens: U,
    /// Classifies the owner of each decoded string.
    nodes: N,
    /// Decodes tokens and maps positions to nodes.
    view: V,
    /// Classifies external targets.
    targets: T,
    /// Supplies the unknown import binding.
    unknown_symbol: S,
}

impl<
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    T,
    S,
    N: NodesServicePort,
    U: TokensServicePort,
> WalkedTargetsService<I, V, T, S, N, U>
{
    /// Retain the selected ports for this worker.
    pub(super) const fn new(
        instruments: I,
        nodes: N,
        tokens: U,
        view: V,
        targets: T,
        unknown_symbol: S,
    ) -> Self {
        Self {
            instruments,
            tokens,
            nodes,
            view,
            targets,
            unknown_symbol,
        }
    }

    /// Skip nested functions and blocks to find the enclosing declaration, rule or stylesheet.
    fn owner(&self, syntax: &Syntax<'_>, at: Position) -> Position {
        let mut place = self.view.parent(syntax, at);
        while let Kind::Node(node) = self.view.kind(syntax, place)
            && self.nodes.category(node) == Category::ComponentValue
        {
            let next = self.view.parent(syntax, place);
            if next == place {
                break;
            }
            place = next;
        }
        place
    }

    /// Find the keyword of an at-rule.
    fn keyword(&self, syntax: &Syntax<'_>, rule: Position) -> Option<Position> {
        self.view
            .children(syntax, rule)
            .iter()
            .copied()
            .find(|child| self.view.kind(syntax, *child) == Kind::Token(Token::AtKeyword))
    }

    /// Exclude URLs in import and namespace rules.
    fn reference(&self, syntax: &Syntax<'_>, at: Position) -> Option<Position> {
        let mut place = self.view.parent(syntax, at);
        while self.view.kind(syntax, place) != Kind::Node(Node::AtRule) {
            let parent = self.view.parent(syntax, place);
            if parent == place {
                return Some(at);
            }
            place = parent;
        }
        let excluded = self.keyword(syntax, place).is_some_and(|kw| {
            matches!(self.view.decoded(syntax, kw), DecodedToken::Recorded(_))
                || <&str>::from(self.view.written(syntax, kw)).eq_ignore_ascii_case(NAMESPACE)
        });
        if excluded { None } else { Some(at) }
    }

    /// Mark the first string of an import as its specifier.
    fn specifier(&self, syntax: &Syntax<'_>, at: Position, rule: Position) -> Flag {
        let is_import = self.view.kind(syntax, rule) == Kind::Node(Node::AtRule)
            && self.keyword(syntax, rule).is_some_and(|kw| {
                matches!(self.view.decoded(syntax, kw), DecodedToken::Recorded(_))
            });
        let first = !is_import
            || !syntax.table[syntax_types::kind_bits(Kind::Token(Token::String))]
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

impl<I, V, T, S, N, U> WalkedTargetsServicePort<I> for WalkedTargetsService<I, V, T, S, N, U>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    N: NodesServicePort,
    U: TokensServicePort,
    T: Targets + Send + Sync + 'static,
    S: Fn(UnknownReason) -> Symbol + Send + Sync + 'static,
{
    fn resolve_target_into(
        &self,
        located: SourcePath<'_>,
        written: NameText<'_>,
        out: &mut TextBuffer,
        joined: &mut TextBuffer,
        parts: &mut TextRanges,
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

    fn reference_rows<'a>(
        &'a self,
        syntax: Syntax<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = ReferenceRow> + 'a {
        let point = PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(TargetWriter.reference_rows)
        ));
        let plain = &syntax.table[syntax_types::kind_bits(Kind::Token(Token::Url))];
        let functions = &syntax.table[syntax_types::kind_bits(Kind::Node(Node::Function))];
        let urls = plain.iter().map(|&at| (at, at));
        let calls = functions.iter().filter_map(move |&at| {
            let token = self
                .view
                .children(&syntax, at)
                .iter()
                .copied()
                .find(|&child| self.view.kind(&syntax, child) == Kind::Token(Token::Function))?;
            Some((at, token))
        });
        let candidates = urls.chain(calls).map(move |(at, token)| {
            let DecodedToken::Recorded(target) = self.view.decoded(&syntax, token) else {
                return UrlRowCandidate::Skip;
            };
            let Some(url) = self.reference(&syntax, at) else {
                return UrlRowCandidate::Skip;
            };
            UrlRowCandidate::Row(ReferenceRow {
                occurrence: self.view.node_cell(&syntax, url),
                owner: self.view.node_cell(&syntax, self.owner(&syntax, url)),
                target: self.view.word(words, target),
                file: syntax.file,
                span: self.view.span_at(&syntax, url),
            })
        });
        let rows = self.tokens.emit_url_rows(candidates);
        self.instruments.measure_pulls(point, rows)
    }
    fn static_import_rows<'a>(
        &'a self,
        syntax: Syntax<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = StaticImportRow> + 'a {
        let point = PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(TargetWriter.static_import_rows)
        ));
        let rows = syntax.table[syntax_types::kind_bits(Kind::Node(Node::AtRule))]
            .iter()
            .filter_map(move |&at| {
                let token = self.keyword(&syntax, at)?;
                let DecodedToken::Recorded(target) = self.view.decoded(&syntax, token) else {
                    return None;
                };
                Some(StaticImportRow {
                    occurrence: self.view.node_cell(&syntax, at),
                    owner: self.view.node_cell(&syntax, self.owner(&syntax, at)),
                    binding: (self.unknown_symbol)(EVERY_RULE),
                    target: self.view.word(words, target),
                    file: syntax.file,
                    span: self.view.span_at(&syntax, at),
                })
            });
        self.instruments.measure_pulls(point, rows)
    }
    fn string_literal_rows<'a>(
        &'a self,
        syntax: Syntax<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = StringLiteralRow> + 'a {
        let point = PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(TargetWriter.string_literal_rows)
        ));
        let selected = &syntax.table[syntax_types::kind_bits(Kind::Token(Token::String))];
        let candidates = selected.iter().map(move |&id| {
            let DecodedToken::Recorded(value) = self.view.decoded(&syntax, id) else {
                return StringRowCandidate::Skip;
            };
            let rule = self.owner(&syntax, id);
            StringRowCandidate::Row(StringLiteralRow {
                occurrence: self.view.node_cell(&syntax, id),
                owner: self.view.node_cell(&syntax, rule),
                value: self.view.word(words, value),
                file: syntax.file,
                span: self.view.span_at(&syntax, id),
                import: self.specifier(&syntax, id, rule),
            })
        });
        let rows = self.nodes.emit_owned_string_rows(candidates);
        self.instruments.measure_pulls(point, rows)
    }
}
