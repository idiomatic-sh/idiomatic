//! Read Rust names and stream references, calls, arguments and attributes in syntax order.
//! A path name joins its segments with `::` and omits generic arguments.
use super::constants::{CFG, CFG_ATTR, CLOSERS, NO_ARGUMENTS, OPENERS, SEPARATOR};
use super::interface::ReferencesServicePort;
use super::types::{Called, Usage};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::scopes::types::Namelessness;
use crate::domain::syntax::types::{Containment, Kind, Leaf};
use crate::domain::syntax::{service as syntax, types as syntax_types};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, CallArgumentRow, Cells, DecoratesRow, Dictionary, ElementReads, FirstToken,
    Instruments, Integer, NameText, Names, PointName, Position, ReferenceRow, StaticCallRow,
    Symbol, Symbols, Tree,
};

/// Whether the path at `at` is a use of a name: `a::b::c` parses as nested qualifier paths, and only the outermost is a reference, and
/// the paths of a `use` are imports.
#[must_use = "discarding the returned value drops computed data"]
fn is_written_use(tree: &Tree<'_>, at: Position) -> Usage {
    if syntax::kind(tree, syntax::parent(tree, at)) != Kind::Node(Node::Path)
        && syntax::is_inside(tree, at, Kind::Node(Node::UseTree)) == Containment::Outside
    {
        Usage::Written
    } else {
        Usage::Skipped
    }
}

/// Streams the requested rows using this worker's file view.
#[derive(Clone, Debug)]
pub(super) struct ReferencesService<I, V, E, C, T, S> {
    /// The provider recorder.
    instruments: I,
    /// Walked file traversal and cell conversion.
    view: V,
    /// Read the syntax elements visited by the file view.
    elements: E,
    /// Encode node identifiers.
    cells: C,
    /// Assemble qualified names in the file symbol table.
    names: T,
    /// Find the scope enclosing each row.
    scopes: S,
}

impl<I: Instruments, V, E, C, T, S> ReferencesService<I, V, E, C, T, S> {
    /// Bind the recorder and file view once per worker.
    pub(super) const fn new(
        instruments: I,
        view: V,
        elements: E,
        cells: C,
        names: T,
        scopes: S,
    ) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            names,
            scopes,
        }
    }
}

impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    T: Names,
    S: ScopesServicePort,
> ReferencesServicePort for ReferencesService<I, V, E, C, T, S>
{
    fn segments(&self, tree: &Tree<'_>, path: Position) -> impl Iterator<Item = Symbol> {
        // Qualifiers nest inward. Start at the innermost path and walk back to the
        // requested path so long names need neither recursion nor a temporary Vec.
        let find = move |at, node| {
            self.elements.children(tree.elements, at).find(|each| {
                self.elements.kind_at(tree.elements, *each)
                    == syntax_types::kind_bits(Kind::Node(node))
            })
        };
        let mut first = path;
        while let Some(inner) = find(first, Node::Path) {
            first = inner;
        }
        std::iter::successors(Some(first), move |at| {
            (*at != path).then(|| self.elements.parent_at(tree.elements, *at))
        })
        .filter_map(move |at| {
            let segment = find(at, Node::PathSegment)?;
            let name = find(segment, Node::NameRef)?;
            match self.elements.first_token_text(tree.elements, name) {
                FirstToken::Text(symbol) => Some(symbol),
                FirstToken::NoToken => None,
            }
        })
    }

    fn name(&self, tree: &Tree<'_>, symbols: &mut Symbols, path: Position) -> Option<Symbol> {
        let mut parts = self.segments(tree, path).peekable();
        let first = parts.next()?;
        if parts.peek().is_none() {
            return Some(first);
        }
        let from = self.names.begin_name(symbols);
        self.names.push_name(symbols, tree.source, first);
        for part in parts {
            self.names.push_text(symbols, NameText::from(SEPARATOR));
            self.names.push_name(symbols, tree.source, part);
        }
        Some(self.names.end_name(symbols, tree.source, from))
    }

    fn is_written_use(&self, tree: &Tree<'_>, at: Position) -> Usage {
        is_written_use(tree, at)
    }

    fn called(&self, tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> Option<Called> {
        if syntax::kind(tree, at) == Kind::Node(Node::CallExpr) {
            let callee = syntax::first_body(tree, at)
                .filter(|each| syntax::kind(tree, *each) == Kind::Node(Node::PathExpr))?;
            let target = syntax::child(tree, callee, Kind::Node(Node::Path))
                .and_then(|path| self.name(tree, symbols, path))?;
            Some(Called { callee, target })
        } else {
            let callee = syntax::child(tree, at, Kind::Node(Node::NameRef))?;
            Some(Called {
                callee,
                target: syntax::name_text(tree, callee)?,
            })
        }
    }

    /// The name an attribute is written with: the path it names, or `cfg` and `cfg_attr` for the two the parser reads apart.
    fn attribute_target(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        attribute: Position,
    ) -> Option<Symbol> {
        let meta = syntax::first_node(tree, attribute)?;
        match syntax::kind(tree, meta) {
            Kind::Node(Node::CfgMeta) => Some(self.view.intern_derived(
                symbols,
                tree.source,
                NameText::from(CFG),
            )),
            Kind::Node(Node::CfgAttrMeta) => Some(self.view.intern_derived(
                symbols,
                tree.source,
                NameText::from(CFG_ATTR),
            )),
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => {
                let path = syntax::child(tree, meta, Kind::Node(Node::Path))?;
                self.name(tree, symbols, path)
            }
        }
    }

    /// The arguments the attribute at `attribute` passes, as written: what its delimiters hold (`Clone, Debug` of `#[derive(Clone, Debug)]`,
    /// `test` of `#[cfg(test)]`), the value of `#[name = value]`, or nothing for an attribute that is only a path.
    fn attribute_arguments(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        attribute: Position,
    ) -> Symbol {
        let arguments = syntax::first_node(tree, attribute).and_then(|meta| {
            if syntax::kind(tree, meta) == Kind::Node(Node::KeyValueMeta) {
                let value = syntax::node_after(tree, meta, Kind::Token(Token::Eq))?;
                return Some((syntax::start(tree, value), syntax::end(tree, value)));
            }
            let delimited = syntax::child(tree, meta, Kind::Node(Node::TokenTree)).unwrap_or(meta);
            let mut tokens = self
                .elements
                .children(tree.elements, delimited)
                .filter(|each| syntax::is_token(tree, *each) == Leaf::Token);
            let open = tokens.find(|each| OPENERS.contains(&syntax::kind(tree, *each)))?;
            let close = tokens
                .filter(|each| CLOSERS.contains(&syntax::kind(tree, *each)))
                .last()?;
            Some((syntax::end(tree, open), syntax::start(tree, close)))
        });
        match arguments {
            Some((from, to)) => {
                self.view
                    .intern_derived(symbols, tree.source, tree.source.row_text(from, to))
            }
            // A path-only attribute has an empty argument spelling, with no source range.
            None => self
                .view
                .intern_derived(symbols, tree.source, NameText::from(NO_ARGUMENTS)),
        }
    }

    fn passed(&self, tree: &Tree<'_>, argument: Position) -> Symbol {
        let mut current = argument;
        loop {
            match syntax::kind(tree, current) {
                Kind::Node(Node::PathExpr) => {
                    let Some(path) = syntax::child(tree, current, Kind::Node(Node::Path)) else {
                        return Symbol::NO_SYMBOL;
                    };
                    let mut parts = self.segments(tree, path);
                    return match (parts.next(), parts.next()) {
                        (Some(only), None) => only,
                        _ => Symbol::NO_SYMBOL,
                    };
                }
                Kind::Node(Node::RefExpr | Node::ParenExpr) => {}
                Kind::Node(Node::PrefixExpr)
                    if syntax::child(tree, current, Kind::Token(Token::Star)).is_some() => {}
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => {
                    return Symbol::NO_SYMBOL;
                }
            }
            match syntax::first_body(tree, current) {
                Some(inner) => current = inner,
                None => return Symbol::NO_SYMBOL,
            }
        }
    }

    fn reference_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = ReferenceRow> {
        let scope = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ReferenceWriter.reference_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let path_kind = syntax_types::kind_bits(Kind::Node(Node::Path));
        self.view
            .visited(tree.elements, VisitScope::WithExpansions)
            .filter_map(move |at| {
                let _span = &scope;
                if self.elements.kind_at(tree.elements, at) != path_kind {
                    return None;
                }
                if self.is_written_use(&tree, at) != Usage::Written {
                    return None;
                }
                let target = self.name(&tree, symbols, at)?;
                let owner = self.scopes.owner(&tree, at);
                Some(ReferenceRow {
                    occurrence: self.cells.node_id(tree.file, at),
                    owner,
                    target: self.view.cell(target, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: syntax::start(&tree, at),
                        end: syntax::end(&tree, at),
                    },
                })
            })
    }
    fn static_call_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = StaticCallRow> {
        let scope = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ReferenceWriter.static_call_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            syntax_types::kind_bits(Kind::Node(Node::CallExpr)),
            syntax_types::kind_bits(Kind::Node(Node::MethodCallExpr)),
        ];
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter_map(move |at| {
                let _span = &scope;
                if !wanted.contains(&self.elements.kind_at(tree.elements, at)) {
                    return None;
                }
                let call = self.called(&tree, symbols, at)?;
                let owner = self.scopes.owner(&tree, at);
                Some(StaticCallRow {
                    occurrence: self.cells.node_id(tree.file, call.callee),
                    owner,
                    target: self.view.cell(call.target, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: syntax::start(&tree, call.callee),
                        end: syntax::end(&tree, call.callee),
                    },
                })
            })
    }
    fn call_argument_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = CallArgumentRow> {
        let scope = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ReferenceWriter.call_argument_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            syntax_types::kind_bits(Kind::Node(Node::CallExpr)),
            syntax_types::kind_bits(Kind::Node(Node::MethodCallExpr)),
        ];

        let mut calls = self
            .view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter(move |at| wanted.contains(&self.elements.kind_at(tree.elements, *at)));
        let mut pending = None;
        std::iter::from_fn(move || {
            let _span = &scope;
            loop {
                if let Some((callee, (ordinal, argument))) =
                    pending.as_mut().and_then(Iterator::next)
                {
                    let position =
                        Integer::from(i64::from(u32::try_from(ordinal).unwrap_or(u32::MAX)));
                    let passed = self.passed(&tree, argument);
                    return Some(CallArgumentRow {
                        call: self.cells.node_id(tree.file, callee),
                        position,
                        expression: self.cells.node_id(tree.file, argument),
                        passes: self.view.cell(passed, symbols, tree.source, words),
                        file: tree.file,
                        span: ByteSpan {
                            start: syntax::start(&tree, argument),
                            end: syntax::end(&tree, argument),
                        },
                    });
                }
                let at = calls.next()?;
                let Some(call) = self.called(&tree, symbols, at) else {
                    continue;
                };
                let receiver = syntax::first_body(&tree, at)
                    .filter(|_| syntax::kind(&tree, at) == Kind::Node(Node::MethodCallExpr));
                let arguments = syntax::child(&tree, at, Kind::Node(Node::ArgList))
                    .into_iter()
                    .flat_map(move |list| self.elements.children(tree.elements, list))
                    .filter(move |each| {
                        syntax::is_token(&tree, *each) == Leaf::Node
                            && syntax::kind(&tree, *each) != Kind::Node(Node::Attr)
                    });
                pending = Some(
                    receiver
                        .into_iter()
                        .chain(arguments)
                        .enumerate()
                        .map(move |entry| (call.callee, entry)),
                );
            }
        })
    }
    fn decorates_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = DecoratesRow> {
        let scope = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ReferenceWriter.decorates_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let attr_kind = syntax_types::kind_bits(Kind::Node(Node::Attr));
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter_map(move |at| {
                let _span = &scope;
                if self.elements.kind_at(tree.elements, at) != attr_kind {
                    return None;
                }
                let declaration = syntax::parent(&tree, at);
                if self.scopes.is_nameless_function(&tree, declaration) != Namelessness::Named {
                    return None;
                }
                let target = self.attribute_target(&tree, symbols, at)?;
                let before = self
                    .elements
                    .children(tree.elements, declaration)
                    .take_while(|each| *each != at)
                    .filter(|each| syntax::kind(&tree, *each) == Kind::Node(Node::Attr))
                    .count();
                let ordinal = Integer::from(i64::from(u32::try_from(before).unwrap_or(u32::MAX)));
                let arguments = self.attribute_arguments(&tree, symbols, at);
                Some(DecoratesRow {
                    occurrence: self.cells.node_id(tree.file, at),
                    declaration: self.cells.node_id(tree.file, declaration),
                    ordinal,
                    target: self.view.cell(target, symbols, tree.source, words),
                    arguments: self.view.cell(arguments, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: syntax::start(&tree, at),
                        end: syntax::end(&tree, at),
                    },
                })
            })
    }
}
