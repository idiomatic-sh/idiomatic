//! Write each binding from a use tree in leaf order.
use super::constants::{GLOB, ROOT, SELF_SEGMENT, UNDERSCORE};
use super::interface::ImportsServicePort;
use super::types::{Ending, Import, Imported, Rooting};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::references::constants::SEPARATOR;
use crate::domain::references::interface::ReferencesServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::{service as syntax, types as syntax_types};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Cells, Dictionary, ElementReads, Instruments, NameText, Names, PointName, Position,
    StaticImportRow, Symbol, Symbols, Tree,
};

/// Whether the `use` tree at `use_tree` starts its path with `::`: on its first segment, or on the tree itself when it writes no path.
fn rooting_of(tree: &Tree<'_>, use_tree: Position) -> Rooting {
    let Some(mut path) = syntax::child(tree, use_tree, Kind::Node(Node::Path)) else {
        return if syntax::child(tree, use_tree, Kind::Token(Token::Colon2)).is_some() {
            Rooting::Absolute
        } else {
            Rooting::Relative
        };
    };
    while let Some(inner) = syntax::child(tree, path, Kind::Node(Node::Path)) {
        path = inner;
    }
    if syntax::child(tree, path, Kind::Node(Node::PathSegment))
        .is_some_and(|segment| syntax::child(tree, segment, Kind::Token(Token::Colon2)).is_some())
    {
        Rooting::Absolute
    } else {
        Rooting::Relative
    }
}

/// The leaves of the `use` tree at `use_tree`, in source order: the trees that name what they bring in, none of the groups above them.
fn leaves(tree: Tree<'_>, use_tree: Position) -> impl Iterator<Item = Position> + '_ {
    (u32::from(use_tree)..=u32::from(syntax::last_descendant(&tree, use_tree)))
        .map(Position::from)
        .filter(move |at| {
            syntax::kind(&tree, *at) == Kind::Node(Node::UseTree)
                && syntax::child(&tree, *at, Kind::Node(Node::UseTreeList)).is_none()
        })
}

/// Reads static import rows for one requested file.
#[derive(Debug)]
pub(super) struct ImportsService<I, V, E, C, S, P, N> {
    /// Kit selected when linking the provider.
    instruments: I,
    /// Walked file traversal and cell conversion.
    view: V,
    /// Read visited syntax elements.
    elements: E,
    /// Encode node identifiers.
    cells: C,
    /// Find the lexical owner.
    scopes: S,
    /// Shared path reader.
    references: P,
    /// Build a qualified name from its segments.
    names: N,
}

impl<I: Instruments, V, E, C, S, P, N> ImportsService<I, V, E, C, S, P, N> {
    /// Bind the worker kit and file access once.
    pub(super) const fn new(
        instruments: I,
        view: V,
        elements: E,
        cells: C,
        scopes: S,
        references: P,
        names: N,
    ) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            scopes,
            references,
            names,
        }
    }
}

impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    S: ScopesServicePort,
    P: ReferencesServicePort,
    N: Names,
> ImportsServicePort for ImportsService<I, V, E, C, S, P, N>
{
    fn static_import_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = StaticImportRow> {
        let scope = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ImportsService.static_import_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let use_kind = syntax_types::kind_bits(Kind::Node(Node::Use));
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter(move |at| self.elements.kind_at(tree.elements, *at) == use_kind)
            .filter_map(move |at| Some((at, syntax::child(&tree, at, Kind::Node(Node::UseTree))?)))
            .flat_map(move |(at, root)| self.leaves(tree, root).map(move |leaf| (at, leaf)))
            .filter_map(move |(at, leaf)| {
                let _span = &scope;
                let import = self.import_of(&tree, symbols, leaf)?;
                let owner = self.scopes.owner(&tree, at);
                Some(StaticImportRow {
                    occurrence: self.cells.node_id(tree.file, leaf),
                    owner,
                    binding: self.view.cell(import.binding, symbols, tree.source, words),
                    target: self.view.cell(import.target, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: syntax::start(&tree, leaf),
                        end: syntax::end(&tree, leaf),
                    },
                })
            })
    }

    fn leaves<'a>(
        &self,
        tree: Tree<'a>,
        use_tree: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        leaves(tree, use_tree)
    }

    fn import_of(&self, tree: &Tree<'_>, symbols: &mut Symbols, leaf: Position) -> Option<Import> {
        let target = self.through(tree, symbols, leaf);
        let target = if syntax::child(tree, leaf, Kind::Token(Token::Star)).is_some() {
            self.joined(
                tree,
                symbols,
                target,
                None,
                rooting_of(tree, leaf),
                Ending::Glob,
            )
        } else {
            target
        }?;
        let binding = match syntax::child(tree, leaf, Kind::Node(Node::Rename)) {
            Some(rename) => {
                match syntax::child(tree, rename, Kind::Node(Node::Name))
                    .and_then(|name| syntax::name_text(tree, name))
                {
                    Some(name) => name,
                    None => {
                        self.view
                            .intern_derived(symbols, tree.source, NameText::from(UNDERSCORE))
                    }
                }
            }
            None => target.last,
        };
        Some(Import {
            binding,
            target: target.target,
        })
    }
}

impl<I, V: FileViewServicePort, E, C, S, P: ReferencesServicePort, N: Names>
    ImportsService<I, V, E, C, S, P, N>
{
    /// The path `prefix` followed by the path at `path` (or nothing), and a glob when `ending` is one.
    fn joined(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        prefix: Option<Imported>,
        path: Option<Position>,
        rooting: Rooting,
        ending: Ending,
    ) -> Option<Imported> {
        let mut last = prefix.map_or(Symbol::NO_SYMBOL, |each| each.last);
        let from = self.names.begin_name(symbols);
        let mut first = true;
        match (prefix, rooting) {
            (Some(each), _) => {
                self.names.push_name(symbols, tree.source, each.target);
                first = false;
            }
            (None, Rooting::Absolute) => self.names.push_text(symbols, NameText::from(ROOT)),
            (None, Rooting::Relative) => {}
        }
        if let Some(path) = path {
            for segment in self.references.segments(tree, path) {
                if !first {
                    self.names.push_text(symbols, NameText::from(SEPARATOR));
                }
                first = false;
                self.names.push_name(symbols, tree.source, segment);
                last = segment;
            }
        }
        if ending == Ending::Glob {
            if !first {
                self.names.push_text(symbols, NameText::from(SEPARATOR));
            }
            first = false;
            self.names.push_text(symbols, NameText::from(GLOB));
            last = self
                .view
                .intern_derived(symbols, tree.source, NameText::from(GLOB));
        }
        if first {
            return None;
        }
        Some(Imported {
            target: self.names.end_name(symbols, tree.source, from),
            last,
        })
    }

    /// The path the `use` tree at `use_tree` names, with the groups above it: a `self` and a tree that writes no path name the group.
    fn through(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        use_tree: Position,
    ) -> Option<Imported> {
        let list = syntax::parent(tree, use_tree);
        let prefix = if syntax::kind(tree, list) == Kind::Node(Node::UseTreeList) {
            let group = syntax::parent(tree, list);
            (syntax::kind(tree, group) == Kind::Node(Node::UseTree))
                .then(|| self.through(tree, symbols, group))
                .flatten()
        } else {
            None
        };
        let path = syntax::child(tree, use_tree, Kind::Node(Node::Path));
        let (mut count, mut only) = (0_i32, Symbol::NO_SYMBOL);
        if let Some(path) = path {
            for segment in self.references.segments(tree, path) {
                count += 1_i32;
                only = segment;
            }
        }
        let only_self = count == 1_i32
            && prefix.is_some()
            && matches!(
                self.view.text_of(symbols, tree.source, only),
                ryo_language::SymbolText::Text(text) if <&str>::from(text) == SELF_SEGMENT
            );
        if only_self || count == 0 {
            prefix
        } else {
            self.joined(
                tree,
                symbols,
                prefix,
                path,
                rooting_of(tree, use_tree),
                Ending::Name,
            )
        }
    }
}
