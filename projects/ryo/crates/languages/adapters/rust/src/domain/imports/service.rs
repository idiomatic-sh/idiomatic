//! Write each binding from a use tree in leaf order.
use super::constants::GLOB;
use super::constants::ROOT;
use super::constants::SELF_SEGMENT;
use super::constants::UNDERSCORE;
use super::interface::ImportsServicePort;
use super::types::Ending;
use super::types::Import;
use super::types::ImportSpelling;
use super::types::Imported;
use super::types::LeafImport;
use super::types::Rooting;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FileParts;
use crate::domain::file_view::types::VisitScope;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::navigation::types::FoundPosition;
use crate::domain::nodes::types::Node;
use crate::domain::references::constants::SEPARATOR;
use crate::domain::references::interface::ReferencesServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::StaticImportRow;
use ryo_language::Symbol;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::names::interface::NamesServicePort as Names;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
/// Rust imports and their worker-bound policies.
#[derive(Clone)]
pub(super) struct ImportsService<I, V, E, C, S, P, N, A> {
    /// Worker recorder.
    instruments: I,
    /// Visited file and symbol access.
    view: V,
    /// Typed syntax element reader.
    elements: E,
    /// Catalog cell encoder.
    cells: C,
    /// Lexical scopes and owners.
    scopes: S,
    /// Resolve name references.
    references: P,
    /// Derived name policy.
    names: N,
    /// Syntax navigation selected by the worker.
    navigation: A,
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    S: ScopesServicePort,
    P: ReferencesServicePort,
    N: Names,
    A: NavigationServicePort,
> ImportsService<I, V, E, C, S, P, N, A>
{
    /// Bind the worker's reader dependencies once.
    pub(super) fn new(
        instruments: I,
        view: V,
        elements: E,
        cells: C,
        scopes: S,
        references: P,
        ImportSpelling { names, navigation }: ImportSpelling<N, A>,
    ) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            scopes,
            references,
            names,
            navigation,
        }
    }
    /// Identify the root of this import path.
    fn rooting_of(&self, tree: &Tree<'_>, use_tree: Position) -> Rooting {
        let FoundPosition::Found(mut path) =
            self.navigation
                .child(tree, use_tree, Kind::Node(Node::Path))
        else {
            return if matches!(
                self.navigation
                    .child(tree, use_tree, Kind::Token(Token::Colon2)),
                FoundPosition::Found(_)
            ) {
                Rooting::Absolute
            } else {
                Rooting::Relative
            };
        };
        while let FoundPosition::Found(inner) =
            self.navigation.child(tree, path, Kind::Node(Node::Path))
        {
            path = inner;
        }
        if matches!(
            self.navigation.child(tree, path, Kind::Node(Node::PathSegment)),
            FoundPosition::Found(segment)
                if matches!(
                    self.navigation
                        .child(tree, segment, Kind::Token(Token::Colon2)),
                    FoundPosition::Found(_)
                )
        ) {
            Rooting::Absolute
        } else {
            Rooting::Relative
        }
    }
    /// Build an import name from its prefix and local path.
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
    /// Resolve an import prefix through nested use trees.
    fn through(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        use_tree: Position,
    ) -> Option<Imported> {
        let list = self.navigation.parent(tree, use_tree);
        let prefix = if self.navigation.kind(tree, list) == Kind::Node(Node::UseTreeList) {
            let group = self.navigation.parent(tree, list);
            (self.navigation.kind(tree, group) == Kind::Node(Node::UseTree))
                .then(|| self.through(tree, symbols, group))
                .flatten()
        } else {
            None
        };
        let path = Option::from(
            self.navigation
                .child(tree, use_tree, Kind::Node(Node::Path)),
        );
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
                SymbolText::Text(text) if <&str>::from(text) == SELF_SEGMENT
            );
        if only_self || count == 0 {
            prefix
        } else {
            self.joined(
                tree,
                symbols,
                prefix,
                path,
                self.rooting_of(tree, use_tree),
                Ending::Name,
            )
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
    A: NavigationServicePort,
> ImportsServicePort for ImportsService<I, V, E, C, S, P, N, A>
{
    fn leaves<'a>(
        &'a self,
        tree: Tree<'a>,
        use_tree: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        (u32::from(use_tree)..=u32::from(self.navigation.last_descendant(&tree, use_tree)))
            .map(Position::from)
            .filter(move |at| {
                self.navigation.kind(&tree, *at) == Kind::Node(Node::UseTree)
                    && self
                        .navigation
                        .child(&tree, *at, Kind::Node(Node::UseTreeList))
                        == FoundPosition::Absent
            })
    }
    fn static_import_rows<'a>(
        &'a self,
        file: FileParts<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = StaticImportRow> + 'a {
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
            .filter_map(move |at| {
                Some((
                    at,
                    Option::from(self.navigation.child(&tree, at, Kind::Node(Node::UseTree)))?,
                ))
            })
            .flat_map(move |(at, root)| self.leaves(tree, root).map(move |leaf| (at, leaf)))
            .filter_map(move |(at, leaf)| {
                let _span = &scope;
                let LeafImport::Bound(import) = self.import_of(&tree, symbols, leaf) else {
                    return None;
                };
                let owner = self.scopes.owner(&tree, at);
                Some(StaticImportRow {
                    occurrence: self.cells.node_id(tree.file, leaf),
                    owner,
                    binding: self.view.cell(import.binding, symbols, tree.source, words),
                    target: self.view.cell(import.target, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: self.navigation.start(&tree, leaf),
                        end: self.navigation.end(&tree, leaf),
                    },
                })
            })
    }
    fn import_of(&self, tree: &Tree<'_>, symbols: &mut Symbols, leaf: Position) -> LeafImport {
        let target = self.through(tree, symbols, leaf);
        let Some(target) = (if matches!(
            self.navigation.child(tree, leaf, Kind::Token(Token::Star)),
            FoundPosition::Found(_)
        ) {
            self.joined(
                tree,
                symbols,
                target,
                None,
                self.rooting_of(tree, leaf),
                Ending::Glob,
            )
        } else {
            target
        }) else {
            return LeafImport::Absent;
        };
        let binding = match self.navigation.child(tree, leaf, Kind::Node(Node::Rename)) {
            FoundPosition::Found(rename) => {
                match Option::from(self.navigation.child(tree, rename, Kind::Node(Node::Name)))
                    .and_then(|name| Option::from(self.navigation.name_text(tree, name)))
                {
                    Some(name) => name,
                    None => {
                        self.view
                            .intern_derived(symbols, tree.source, NameText::from(UNDERSCORE))
                    }
                }
            }
            FoundPosition::Absent => target.last,
        };
        LeafImport::Bound(Import {
            binding,
            target: target.target,
        })
    }
}
