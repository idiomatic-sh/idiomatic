//! Write each binding from a use tree in leaf order.

use super::constants::{GLOB, ROOT, SELF_SEGMENT, UNDERSCORE};
use super::types::{Ending, Import, Imported, Rooting};
use crate::domain::file_view::interface::ReadFile as _;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::references::constants::SEPARATOR;
use crate::domain::references::interface::References as _;
use crate::domain::references::service::ReferencesService;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use ryo_language::{ByteSpan, Cells as _, CellsService, ElementReads as _, StaticImportRow};

use crate::domain::syntax::service::{
    child, end, kind, kind_bits, last_descendant, name_text, parent, start,
};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Tree;

/// The path `prefix` followed by the path at `path` (or nothing), and a glob when `ending` is one.
fn joined(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    prefix: Option<Imported>,
    path: Option<ryo_language::Position>,
    rooting: Rooting,
    ending: Ending,
) -> Option<Imported> {
    let mut last = prefix.map_or(ryo_language::NO_SYMBOL, |each| each.last);
    let from = ryo_language::Names::begin_name(&ryo_language::NamesService, symbols);
    let mut first = true;
    match (prefix, rooting) {
        (Some(each), _) => {
            ryo_language::Names::push_name(
                &ryo_language::NamesService,
                symbols,
                tree.source,
                each.target,
            );
            first = false;
        }
        (None, Rooting::Absolute) => ryo_language::Names::push_text(
            &ryo_language::NamesService,
            symbols,
            ryo_language::NameText::from(ROOT),
        ),
        (None, Rooting::Relative) => {}
    }
    if let Some(path) = path {
        ReferencesService.segments(tree, path, &mut |segment| {
            if !first {
                ryo_language::Names::push_text(
                    &ryo_language::NamesService,
                    symbols,
                    ryo_language::NameText::from(SEPARATOR),
                );
            }
            first = false;
            ryo_language::Names::push_name(
                &ryo_language::NamesService,
                symbols,
                tree.source,
                segment,
            );
            last = segment;
        });
    }
    if ending == Ending::Glob {
        if !first {
            ryo_language::Names::push_text(
                &ryo_language::NamesService,
                symbols,
                ryo_language::NameText::from(SEPARATOR),
            );
        }
        first = false;
        ryo_language::Names::push_text(
            &ryo_language::NamesService,
            symbols,
            ryo_language::NameText::from(GLOB),
        );
        last = ryo_language::SymbolTable::intern_derived(
            &ryo_language::SymbolTableService,
            symbols,
            tree.source,
            ryo_language::NameText::from(GLOB),
        );
    }
    if first {
        return None;
    }
    Some(Imported {
        target: ryo_language::Names::end_name(
            &ryo_language::NamesService,
            symbols,
            tree.source,
            from,
        ),
        last,
    })
}

/// Whether the `use` tree at `use_tree` starts its path with `::`: on its first segment, or on the tree itself when it writes no path.
fn rooting_of(tree: &Tree<'_>, use_tree: ryo_language::Position) -> Rooting {
    let Some(mut path) = child(tree, use_tree, Kind::Node(Node::Path)) else {
        return if child(tree, use_tree, Kind::Token(Token::Colon2)).is_some() {
            Rooting::Absolute
        } else {
            Rooting::Relative
        };
    };
    while let Some(inner) = child(tree, path, Kind::Node(Node::Path)) {
        path = inner;
    }
    if child(tree, path, Kind::Node(Node::PathSegment))
        .is_some_and(|segment| child(tree, segment, Kind::Token(Token::Colon2)).is_some())
    {
        Rooting::Absolute
    } else {
        Rooting::Relative
    }
}

/// The leaves of the `use` tree at `use_tree`, in source order: the trees that name what they bring in, none of the groups above them.
fn leaves<'a>(
    tree: &'a Tree<'a>,
    use_tree: ryo_language::Position,
) -> impl Iterator<Item = ryo_language::Position> + 'a {
    (u32::from(use_tree)..=u32::from(last_descendant(tree, use_tree)))
        .map(ryo_language::Position::from)
        .filter(|at| {
            kind(tree, *at) == Kind::Node(Node::UseTree)
                && child(tree, *at, Kind::Node(Node::UseTreeList)).is_none()
        })
}

/// What the groups above the `use` tree at `use_tree` write: the path down to the group it is in.
fn above(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    use_tree: ryo_language::Position,
) -> Option<Imported> {
    let list = parent(tree, use_tree);
    if kind(tree, list) != Kind::Node(Node::UseTreeList) {
        return None;
    }
    let group = parent(tree, list);
    (kind(tree, group) == Kind::Node(Node::UseTree)).then(|| through(tree, symbols, group))?
}

/// The path the `use` tree at `use_tree` names, with the groups above it: a `self` and a tree that writes no path name the group.
fn through(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    use_tree: ryo_language::Position,
) -> Option<Imported> {
    let prefix = above(tree, symbols, use_tree);
    let path = child(tree, use_tree, Kind::Node(Node::Path));
    let (mut count, mut only) = (0_i32, ryo_language::NO_SYMBOL);
    if let Some(path) = path {
        ReferencesService.segments(tree, path, &mut |segment| {
            count += 1_i32;
            only = segment;
        });
    }
    let only_self = count == 1_i32
        && prefix.is_some()
        && matches!(
            ryo_language::SymbolTable::text_of(
                &ryo_language::SymbolTableService,
                symbols,
                tree.source,
                only,
            ),
            ryo_language::SymbolText::Text(text) if <&str>::from(text) == SELF_SEGMENT
        );
    if only_self || count == 0 {
        prefix
    } else {
        joined(
            tree,
            symbols,
            prefix,
            path,
            rooting_of(tree, use_tree),
            Ending::Name,
        )
    }
}

/// What the leaf at `leaf` brings in: the name it binds and the path it imports; nothing for a leaf that names nothing.
fn import_of(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    leaf: ryo_language::Position,
) -> Option<Import> {
    let target = through(tree, symbols, leaf);
    let target = if child(tree, leaf, Kind::Token(Token::Star)).is_some() {
        joined(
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
    let binding = match child(tree, leaf, Kind::Node(Node::Rename)) {
        Some(rename) => {
            match child(tree, rename, Kind::Node(Node::Name)).and_then(|name| name_text(tree, name))
            {
                Some(name) => name,
                None => ryo_language::SymbolTable::intern_derived(
                    &ryo_language::SymbolTableService,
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

/// Reads static import rows for one requested file.
#[derive(Debug)]
pub(crate) struct ImportsService<'i, I> {
    /// Kit selected when linking the provider.
    instruments: &'i I,
}

impl<'i, I> ImportsService<'i, I> {
    /// Borrow the worker kit for a requested file batch.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> super::interface::Imports for ImportsService<'_, I> {
    fn static_import_rows(
        &self,
        file: FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<StaticImportRow>,
    ) {
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ImportsService.static_import_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let use_kind = kind_bits(Kind::Node(Node::Use));
        for at in ryo_language::ElementReadsService.visited(tree.elements, VisitScope::OwnOnly) {
            if ryo_language::ElementReadsService.kind_at(tree.elements, at) != use_kind {
                continue;
            }
            let Some(use_tree) = child(&tree, at, Kind::Node(Node::UseTree)) else {
                continue;
            };
            for leaf in self.leaves(&tree, use_tree) {
                let Some(import) = self.import_of(&tree, symbols, leaf) else {
                    continue;
                };
                let owner = ScopesService.owner(&tree, at);
                rows.write(StaticImportRow {
                    occurrence: CellsService.node_id(tree.file, leaf),
                    owner: ryo_language::ElementReadsService.cell(
                        owner,
                        symbols,
                        tree.source,
                        words,
                    ),
                    binding: ryo_language::ElementReadsService.cell(
                        import.binding,
                        symbols,
                        tree.source,
                        words,
                    ),
                    target: ryo_language::ElementReadsService.cell(
                        import.target,
                        symbols,
                        tree.source,
                        words,
                    ),
                    file: tree.file,
                    span: ByteSpan {
                        start: start(&tree, leaf),
                        end: end(&tree, leaf),
                    },
                });
            }
        }
        self.instruments.leave(start_point, &[]);
    }

    fn leaves<'a>(
        &self,
        tree: &'a Tree<'a>,
        use_tree: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a {
        leaves(tree, use_tree)
    }

    fn import_of(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        leaf: ryo_language::Position,
    ) -> Option<Import> {
        import_of(tree, symbols, leaf)
    }
}
