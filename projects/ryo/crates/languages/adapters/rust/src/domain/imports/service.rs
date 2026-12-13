//! Write each binding from a use tree in leaf order.

use super::constants::{GLOB, ROOT, SELF_SEGMENT, UNDERSCORE};
use super::types::{Ending, Import, Imported, Rooting};
use crate::domain::file_view::interface::ReadFile;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::references::constants::SEPARATOR;
use crate::domain::rust_syntax::interface::RustSyntax as _;
use crate::domain::syntax::service::kind_bits;
use ryo_language::{ByteSpan, StaticImportRow};

use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Tree;

/// Write the `static_import` relation using the reader and recorder chosen for this walk.
pub(crate) struct ImportsService<V, I, R, N, T, S, C> {
    /// File traversal and cell conversion.
    reader: V,
    /// Worker measuring kit.
    instruments: I,
    /// Path and call reader.
    references: R,
    /// Composite name builder.
    names: N,
    /// Symbol table operations.
    symbols: T,
    /// Lexical ownership.
    scopes: S,
    /// Node identities.
    cells: C,
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    R: crate::domain::references::interface::ReadReferences,
    N: ryo_language::Names,
    T: ryo_language::SymbolTable,
    S: crate::domain::scopes::interface::ReadScopes,
    C: ryo_language::Cells,
> ImportsService<V, I, R, N, T, S, C>
{
    /// Whether the `use` tree at `use_tree` starts its path with `::`: on its first segment, or on the tree itself when it writes no path.
    fn rooting_of(&self, tree: &Tree<'_>, use_tree: ryo_language::Position) -> Rooting {
        let syntax = self.reader.syntax();
        let Some(mut path) = syntax.child(tree, use_tree, Kind::Node(Node::Path)) else {
            return if syntax
                .child(tree, use_tree, Kind::Token(Token::Colon2))
                .is_some()
            {
                Rooting::Absolute
            } else {
                Rooting::Relative
            };
        };
        while let Some(inner) = syntax.child(tree, path, Kind::Node(Node::Path)) {
            path = inner;
        }
        if syntax
            .child(tree, path, Kind::Node(Node::PathSegment))
            .is_some_and(|segment| {
                syntax
                    .child(tree, segment, Kind::Token(Token::Colon2))
                    .is_some()
            })
        {
            Rooting::Absolute
        } else {
            Rooting::Relative
        }
    }
    /// Bind the readers selected for this worker.
    #[must_use = "keep the selected worker"]
    pub(crate) const fn new(
        reader: V,
        instruments: I,
        references: R,
        names: N,
        symbols: T,
        scopes: S,
        cells: C,
    ) -> Self {
        Self {
            reader,
            instruments,
            references,
            names,
            symbols,
            scopes,
            cells,
        }
    }
    /// The path `prefix` followed by the path at `path` (or nothing), and a glob when `ending` is one.
    fn joined(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        prefix: Option<Imported>,
        path: Option<ryo_language::Position>,
        rooting: Rooting,
        ending: Ending,
    ) -> Option<Imported> {
        let mut last = prefix.map_or(ryo_language::NO_SYMBOL, |each| each.last);
        let from = self.names.begin_name(symbols);
        let mut first = true;
        match (prefix, rooting) {
            (Some(each), _) => {
                self.names.push_name(symbols, tree.source, each.target);
                first = false;
            }
            (None, Rooting::Absolute) => self
                .names
                .push_text(symbols, ryo_language::NameText::from(ROOT)),
            (None, Rooting::Relative) => {}
        }
        if let Some(path) = path {
            self.references.segments(tree, path, &mut |segment| {
                if !first {
                    self.names
                        .push_text(symbols, ryo_language::NameText::from(SEPARATOR));
                }
                first = false;
                self.names.push_name(symbols, tree.source, segment);
                last = segment;
            });
        }
        if ending == Ending::Glob {
            if !first {
                self.names
                    .push_text(symbols, ryo_language::NameText::from(SEPARATOR));
            }
            first = false;
            self.names
                .push_text(symbols, ryo_language::NameText::from(GLOB));
            last = self.symbols.intern_derived(
                symbols,
                tree.source,
                ryo_language::NameText::from(GLOB),
            );
        }
        if first {
            return None;
        }
        Some(Imported {
            target: self.names.end_name(symbols, tree.source, from),
            last,
        })
    }
    /// What the groups above the `use` tree at `use_tree` write: the path down to the group it is in.
    fn above(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        use_tree: ryo_language::Position,
    ) -> Option<Imported> {
        let syntax = self.reader.syntax();
        let list = syntax.parent(tree, use_tree);
        if syntax.kind(tree, list) != Kind::Node(Node::UseTreeList) {
            return None;
        }
        let group = syntax.parent(tree, list);
        (syntax.kind(tree, group) == Kind::Node(Node::UseTree))
            .then(|| self.through(tree, symbols, group))?
    }
    /// The path the `use` tree at `use_tree` names, with the groups above it: a `self` and a tree that writes no path name the group.
    fn through(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        use_tree: ryo_language::Position,
    ) -> Option<Imported> {
        let prefix = self.above(tree, symbols, use_tree);
        let path = self
            .reader
            .syntax()
            .child(tree, use_tree, Kind::Node(Node::Path));
        let (mut count, mut only) = (0_i32, ryo_language::NO_SYMBOL);
        if let Some(path) = path {
            self.references.segments(tree, path, &mut |segment| {
                count += 1_i32;
                only = segment;
            });
        }
        let only_self = count == 1_i32
            && prefix.is_some()
            && matches!(
                self.symbols.text_of(symbols,
                    tree.source,
                    only,
                ),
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
                self.rooting_of(tree, use_tree),
                Ending::Name,
            )
        }
    }
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    R: crate::domain::references::interface::ReadReferences,
    N: ryo_language::Names,
    T: ryo_language::SymbolTable,
    S: crate::domain::scopes::interface::ReadScopes,
    C: ryo_language::Cells,
> super::interface::Imports for ImportsService<V, I, R, N, T, S, C>
{
    fn static_import_rows(
        &self,
        file: FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<StaticImportRow>,
    ) {
        let syntax = self.reader.syntax();
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ImportsService.static_import_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let use_kind = kind_bits(Kind::Node(Node::Use));
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if self.reader.element_kind(tree.elements, at) != use_kind {
                continue;
            }
            let Some(use_tree) = syntax.child(&tree, at, Kind::Node(Node::UseTree)) else {
                continue;
            };
            for leaf in self.leaves(&tree, use_tree) {
                let Some(import) = self.import_of(&tree, symbols, leaf) else {
                    continue;
                };
                let owner = self.scopes.owner(&tree, at);
                rows.write(StaticImportRow {
                    occurrence: self.cells.node_id(tree.file, leaf),
                    owner: self.reader.cell(owner, symbols, tree.source, words),
                    binding: self
                        .reader
                        .cell(import.binding, symbols, tree.source, words),
                    target: self.reader.cell(import.target, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: syntax.start(&tree, leaf),
                        end: syntax.end(&tree, leaf),
                    },
                });
            }
        }
        self.instruments.leave(start_point, &[]);
    }

    fn leaves<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        use_tree: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a {
        let syntax = self.reader.syntax();
        (u32::from(use_tree)..=u32::from(syntax.last_descendant(tree, use_tree)))
            .map(ryo_language::Position::from)
            .filter(|at| {
                syntax.kind(tree, *at) == Kind::Node(Node::UseTree)
                    && syntax
                        .child(tree, *at, Kind::Node(Node::UseTreeList))
                        .is_none()
            })
    }

    fn import_of(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        leaf: ryo_language::Position,
    ) -> Option<Import> {
        let syntax = self.reader.syntax();
        let target = self.through(tree, symbols, leaf);
        let target = if syntax.child(tree, leaf, Kind::Token(Token::Star)).is_some() {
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
        }?;
        let binding = match syntax.child(tree, leaf, Kind::Node(Node::Rename)) {
            Some(rename) => {
                match syntax
                    .child(tree, rename, Kind::Node(Node::Name))
                    .and_then(|name| syntax.name_text(tree, name))
                {
                    Some(name) => name,
                    None => self.symbols.intern_derived(
                        symbols,
                        tree.source,
                        ryo_language::NameText::from(UNDERSCORE),
                    ),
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
