//! Stream attribute paths in the order in which they are written.
use super::interface::AttributePathsServicePort;
use super::types::PathExtent;
use super::types::Segmenthood;
use super::types::Significance;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FileParts;
use crate::domain::file_view::types::VisitScope;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Containment;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Leaf;
use crate::domain::tokens::types::Token;
use ryo_language::AttributePathRow;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::{ByteSpan, Element};

use crate::domain::file_view::types::RustTree;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use crate::domain::spelling::interface::SpellingServicePort as Names;
use crate::domain::spelling::types::Names as NameBuffer;
use crate::domain::spelling::types::RustSpelling;
/// Rust attribute paths and their worker-bound policies.
#[derive(Clone)]
pub(super) struct AttributePathsService<I, V, E, C, A, N> {
    /// Worker recorder.
    instruments: I,
    /// Visited file and symbol access.
    view: V,
    /// Typed syntax element reader.
    elements: E,
    /// Catalog cell encoder.
    cells: C,
    /// Syntax navigation selected by the worker.
    navigation: A,
    /// Derived name policy.
    names: N,
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: Columns,
    C: Cells,
    A: NavigationServicePort,
    N: Names,
> AttributePathsService<I, V, E, C, A, N>
{
    /// Bind the worker's reader dependencies once.
    pub(super) const fn new(
        instruments: I,
        view: V,
        elements: E,
        cells: C,
        navigation: A,
        names: N,
    ) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            navigation,
            names,
        }
    }
    /// Read a contiguous path beginning at the first segment.
    fn path_from(&self, tree: &RustTree<'_>, first: Position, end: Position) -> Option<PathExtent> {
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
    /// Find the end of a path separator before the given boundary.
    fn separator_end(&self, tree: &RustTree<'_>, at: Position, end: Position) -> Option<Position> {
        let colon =
            |each: &Position| self.navigation.kind(tree, *each) == Kind::Token(Token::Colon);
        Some(at)
            .filter(colon)
            .and_then(|first| self.next_sibling(tree, first, end))
            .filter(colon)
    }
    /// Skip trivia up to the enclosing boundary.
    fn significant(
        &self,
        tree: &RustTree<'_>,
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
    /// Find the next significant element after this position.
    fn significant_after(
        &self,
        tree: &RustTree<'_>,
        at: Position,
        end: Position,
    ) -> Option<Position> {
        self.significant(tree, self.next_sibling(tree, at, end), end)
    }
    /// Advance past this subtree to a following sibling.
    fn next_sibling(&self, tree: &RustTree<'_>, at: Position, end: Position) -> Option<Position> {
        let child = Element::from((tree.elements, at));
        if self.navigation.parent(tree, at) != end {
            return None;
        }
        let Ok(index) = usize::try_from(u32::from(child.ordinal)) else {
            return None;
        };
        Element::from((tree.elements, end))
            .children
            .get(index + 1)
            .copied()
    }
    /// Classify trivia while scanning path tokens.
    fn significance(&self, tree: &RustTree<'_>, at: Position) -> Significance {
        if matches!(
            self.navigation.kind(tree, at),
            Kind::Token(Token::Whitespace | Token::Comment)
        ) {
            Significance::Skipped
        } else {
            Significance::Read
        }
    }
    /// Check whether the token may form a path segment.
    fn segmenthood(&self, tree: &RustTree<'_>, at: Position) -> Segmenthood {
        if matches!(
            self.navigation.kind(tree, at),
            Kind::Token(
                Token::Ident | Token::SelfKw | Token::SuperKw | Token::CrateKw | Token::SelfTypeKw
            )
        ) {
            Segmenthood::Segment
        } else {
            Segmenthood::Other
        }
    }
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: Columns,
    C: Cells,
    A: NavigationServicePort,
    N: Names,
> AttributePathsServicePort for AttributePathsService<I, V, E, C, A, N>
{
    fn written_paths<'a>(
        &'a self,
        tree: &'a RustTree<'a>,
        at: Position,
    ) -> impl Iterator<Item = PathExtent> + 'a {
        let inside =
            self.navigation.is_inside(tree, at, Kind::Node(Node::Attr)) == Containment::Inside;
        let mut single = (inside
            && self.navigation.kind(tree, at) == Kind::Node(Node::Path)
            && self.navigation.kind(tree, self.navigation.parent(tree, at))
                != Kind::Node(Node::Path))
        .then_some(PathExtent {
            first: at,
            last: at,
        });
        let mut cursor = (inside && self.navigation.kind(tree, at) == Kind::Node(Node::TokenTree))
            .then(|| Columns::children(&self.elements, tree.elements, at).next())
            .flatten();
        let end = at;
        (0..=Element::from((tree.elements, at)).children.len()).map_while(move |_| {
            if let Some(path) = single.take() {
                return Some(path);
            }
            loop {
                let first = self.significant(tree, cursor, end)?;
                match self.path_from(tree, first, end) {
                    Some(path) => {
                        cursor = self.next_sibling(tree, path.last, end);
                        return Some(path);
                    }
                    None => cursor = self.next_sibling(tree, first, end),
                }
            }
        })
    }
    fn path_name(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        path: PathExtent,
    ) -> RustSpelling {
        let begun = Names::begin_name(&self.names, symbols);
        let mut each = path.first;
        'path: loop {
            if self.navigation.is_token(tree, each) == Leaf::Token
                && self.significance(tree, each) == Significance::Read
            {
                Names::push_span(
                    &self.names,
                    symbols,
                    tree.source,
                    self.navigation.start(tree, each),
                    self.navigation.end(tree, each),
                );
            }
            if let Some(child) = Element::from((tree.elements, each)).children.first() {
                each = *child;
                continue;
            }
            // Walk out of completed nested path segments without scanning unrelated tokens.
            loop {
                if each == path.last {
                    break 'path;
                }
                let parent = self.navigation.parent(tree, each);
                if let Some(next) = self.next_sibling(tree, each, parent) {
                    each = next;
                    break;
                }
                if parent == each {
                    return Names::end_name(&self.names, symbols, begun);
                }
                each = parent;
            }
        }
        Names::end_name(&self.names, symbols, begun)
    }
    fn attribute_path_rows<'a>(
        &'a self,
        file: &'a mut FileParts<'_>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = AttributePathRow> + 'a {
        let span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(AttributePathsService.attribute_path_rows)
        )));
        let tree = &file.tree;
        let symbols = &mut *file.symbols;
        let wanted = [
            syntax_types::kind_bits(Kind::Node(Node::Path)),
            syntax_types::kind_bits(Kind::Node(Node::TokenTree)),
        ];
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter(move |&at| {
                let _span = &span;
                wanted.contains(&self.elements.kind_at(tree.elements, at))
            })
            .flat_map(move |at| self.written_paths(tree, at))
            .map(move |path| {
                let name = self.path_name(tree, symbols, path);
                AttributePathRow {
                    id: self.cells.node_id(tree.file, path.first),
                    name: self.view.cell(name, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: self.navigation.start(tree, path.first),
                        end: self.navigation.end(tree, path.last),
                    },
                }
            })
    }
}
