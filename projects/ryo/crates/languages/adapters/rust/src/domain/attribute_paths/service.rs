//! Stream attribute paths in the order in which they are written.

use crate::domain::file_view::interface::ReadFile;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::rust_syntax::interface::RustSyntax as _;
use crate::domain::syntax::service::kind_bits;
use ryo_language::{AttributePathRow, ByteSpan};
use ryo_language::{Position, Tree};

use super::types::{PathExtent, Segmenthood, Significance};
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::{Containment, Kind, Leaf};
use crate::domain::tokens::types::Token;

/// Write the `attribute_path` relation using the reader and recorder chosen for this walk.
pub(crate) struct AttributePathsService<V, I, E, N, C> {
    /// File traversal and cell conversion.
    reader: V,
    /// Worker measuring kit.
    instruments: I,
    /// Element traversal.
    elements: E,
    /// Composite name builder.
    names: N,
    /// Node identities.
    cells: C,
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    E: ryo_language::ElementReads,
    N: ryo_language::Names,
    C: ryo_language::Cells,
> AttributePathsService<V, I, E, N, C>
{
    /// The path that starts at `first` among a token tree's children, when one does: an optional `::`, a segment, then `::` and a
    /// segment as long as they follow.
    fn path_from(&self, tree: &Tree<'_>, first: Position, end: Position) -> Option<PathExtent> {
        let segment = match self.separator_end(tree, first, end) {
            Some(second) => self.significant_after(tree, second, end)?,
            None => first,
        };
        if self.segmenthood(tree, segment) != Segmenthood::Segment {
            return None;
        }
        let mut last = segment;
        while let Some(next) = self
            .significant_after(tree, last, end)
            .and_then(|colon| self.separator_end(tree, colon, end))
            .and_then(|second| self.significant_after(tree, second, end))
            .filter(|each| self.segmenthood(tree, *each) == Segmenthood::Segment)
        {
            last = next;
        }
        Some(PathExtent { first, last })
    }
    /// The second `:` of a `::` that starts at `at`, when one does: the very next sibling, since rustc joins only colons that touch.
    fn separator_end(&self, tree: &Tree<'_>, at: Position, end: Position) -> Option<Position> {
        let colon =
            |each: &Position| self.reader.syntax().kind(tree, *each) == Kind::Token(Token::Colon);
        Some(at)
            .filter(colon)
            .and_then(|first| self.next_sibling(tree, first, end))
            .filter(colon)
    }
    /// The first sibling from `from` on that is neither whitespace nor a comment.
    fn significant(
        &self,
        tree: &Tree<'_>,
        from: Option<Position>,
        end: Position,
    ) -> Option<Position> {
        let mut at = from;
        while let Some(each) = at {
            if self.significance(tree, each) == Significance::Read {
                return Some(each);
            }
            at = self.next_sibling(tree, each, end);
        }
        None
    }
    /// The first sibling after `at` that is neither whitespace nor a comment.
    fn significant_after(&self, tree: &Tree<'_>, at: Position, end: Position) -> Option<Position> {
        self.significant(tree, self.next_sibling(tree, at, end), end)
    }
    /// The sibling after `at`, within the token tree that ends at `end`.
    fn next_sibling(&self, tree: &Tree<'_>, at: Position, end: Position) -> Option<Position> {
        let next = Position::from(u32::from(self.reader.syntax().last_descendant(tree, at)) + 1);
        (u32::from(next) <= u32::from(end)).then_some(next)
    }
    /// Whether a path reads the element at `at` or skips it as whitespace or a comment.
    fn significance(&self, tree: &Tree<'_>, at: Position) -> Significance {
        if matches!(
            self.reader.syntax().kind(tree, at),
            Kind::Token(Token::Whitespace | Token::Comment)
        ) {
            Significance::Skipped
        } else {
            Significance::Read
        }
    }
    /// Whether the token at `at` can be a path segment: an identifier, `self`, `super`, `crate` or `Self`.
    fn segmenthood(&self, tree: &Tree<'_>, at: Position) -> Segmenthood {
        if matches!(
            self.reader.syntax().kind(tree, at),
            Kind::Token(
                Token::Ident | Token::SelfKw | Token::SuperKw | Token::CrateKw | Token::SelfTypeKw
            )
        ) {
            Segmenthood::Segment
        } else {
            Segmenthood::Other
        }
    }
    /// Bind the readers selected for this worker.
    #[must_use = "keep the selected worker"]
    pub(crate) const fn new(reader: V, instruments: I, elements: E, names: N, cells: C) -> Self {
        Self {
            reader,
            instruments,
            elements,
            names,
            cells,
        }
    }
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    E: ryo_language::ElementReads,
    N: ryo_language::Names,
    C: ryo_language::Cells,
> super::interface::AttributePaths for AttributePathsService<V, I, E, N, C>
{
    fn attribute_path_rows(
        &self,
        file: FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<AttributePathRow>,
    ) {
        let syntax = self.reader.syntax();
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(AttributePathsService.attribute_path_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            kind_bits(Kind::Node(Node::Path)),
            kind_bits(Kind::Node(Node::TokenTree)),
        ];
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.reader.element_kind(tree.elements, at)) {
                continue;
            }
            for path in self.written_paths(&tree, at) {
                let name = self.path_name(&tree, symbols, path);
                rows.write(AttributePathRow {
                    id: self.cells.node_id(tree.file, path.first),
                    name: self.reader.cell(name, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: syntax.start(&tree, path.first),
                        end: syntax.end(&tree, path.last),
                    },
                });
            }
        }
        self.instruments.leave(start_point, &[]);
    }

    fn written_paths<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        at: Position,
    ) -> impl Iterator<Item = PathExtent> + 'a {
        let syntax = self.reader.syntax();
        let inside = syntax.is_inside(tree, at, Kind::Node(Node::Attr)) == Containment::Inside;
        let single = (inside
            && syntax.kind(tree, at) == Kind::Node(Node::Path)
            && syntax.kind(tree, syntax.parent(tree, at)) != Kind::Node(Node::Path))
        .then_some(PathExtent {
            first: at,
            last: at,
        });
        let tokens = inside && syntax.kind(tree, at) == Kind::Node(Node::TokenTree);
        let end = syntax.last_descendant(tree, at);
        let mut consumed = at;
        let paths = self
            .elements
            .children(tree.elements, at)
            .take_while(move |_| tokens)
            .filter_map(move |first| {
                if first <= consumed || self.significance(tree, first) != Significance::Read {
                    return None;
                }
                let path = self.path_from(tree, first, end)?;
                consumed = path.last;
                Some(path)
            });
        single.into_iter().chain(paths)
    }

    fn path_name(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        path: PathExtent,
    ) -> ryo_language::Symbol {
        let syntax = self.reader.syntax();
        let begun = self.names.begin_name(symbols);
        for each in u32::from(path.first)..=u32::from(syntax.last_descendant(tree, path.last)) {
            let each = Position::from(each);
            if syntax.is_token(tree, each) == Leaf::Token
                && self.significance(tree, each) == Significance::Read
            {
                self.names.push_span(
                    symbols,
                    tree.source,
                    syntax.start(tree, each),
                    syntax.end(tree, each),
                );
            }
        }
        self.names.end_name(symbols, tree.source, begun)
    }
}
