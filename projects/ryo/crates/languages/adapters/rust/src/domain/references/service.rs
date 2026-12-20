//! Read Rust names and stream references, calls, arguments and attributes in syntax order.
use super::constants::CFG;
use super::constants::CFG_ATTR;
use super::constants::CLOSERS;
use super::constants::NO_ARGUMENTS;
use super::constants::OPENERS;
use super::constants::SEPARATOR;
use super::interface::ReferencesServicePort;
use super::types::AttributeTarget;
use super::types::CallTarget;
use super::types::Called;
use super::types::PathName;
use super::types::Usage;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FileParts;
use crate::domain::file_view::types::VisitScope;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::navigation::types::FoundPosition;
use crate::domain::navigation::types::FoundSymbol;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::scopes::types::Namelessness;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Containment;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Leaf;
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;
use ryo_language::CallArgumentRow;
use ryo_language::CellsServicePort as Cells;
use ryo_language::DecoratesRow;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::ReferenceRow;
use ryo_language::StaticCallRow;
use ryo_language::Symbol;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::element_reads::types::FirstToken;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::names::interface::NamesServicePort as Names;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
/// Rust references and their worker-bound policies.
#[derive(Clone)]
pub(super) struct ReferencesService<I, V, E, C, N, S, A> {
    /// Worker recorder.
    instruments: I,
    /// Visited file and symbol access.
    view: V,
    /// Typed syntax element reader.
    elements: E,
    /// Catalog cell encoder.
    cells: C,
    /// Derived name policy.
    names: N,
    /// Lexical scopes and owners.
    scopes: S,
    /// Syntax navigation selected by the worker.
    navigation: A,
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    N: Names,
    S: ScopesServicePort,
    A: NavigationServicePort,
> ReferencesService<I, V, E, C, N, S, A>
{
    /// Bind the worker's reader dependencies once.
    pub(super) const fn new(
        instruments: I,
        view: V,
        elements: E,
        cells: C,
        names: N,
        scopes: S,
        navigation: A,
    ) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            names,
            scopes,
            navigation,
        }
    }
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    N: Names,
    S: ScopesServicePort,
    A: NavigationServicePort,
> ReferencesServicePort for ReferencesService<I, V, E, C, N, S, A>
{
    fn is_written_use(&self, tree: &Tree<'_>, at: Position) -> Usage {
        if self.navigation.kind(tree, self.navigation.parent(tree, at)) != Kind::Node(Node::Path)
            && self
                .navigation
                .is_inside(tree, at, Kind::Node(Node::UseTree))
                == Containment::Outside
        {
            Usage::Written
        } else {
            Usage::Skipped
        }
    }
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
        let mut current = Some(first);
        (u32::from(path)..=u32::from(first))
            .map_while(move |_| {
                let at = current?;
                current = (at != path).then(|| self.elements.parent_at(tree.elements, at));
                Some(at)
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
    fn name(&self, tree: &Tree<'_>, symbols: &mut Symbols, path: Position) -> PathName {
        let mut parts = self.segments(tree, path).peekable();
        let Some(first) = parts.next() else {
            return PathName::Absent;
        };
        if parts.peek().is_none() {
            return PathName::Named(first);
        }
        let from = self.names.begin_name(symbols);
        self.names.push_name(symbols, tree.source, first);
        for part in parts {
            self.names.push_text(symbols, NameText::from(SEPARATOR));
            self.names.push_name(symbols, tree.source, part);
        }
        PathName::Named(self.names.end_name(symbols, tree.source, from))
    }
    fn called(&self, tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> CallTarget {
        if self.navigation.kind(tree, at) == Kind::Node(Node::CallExpr) {
            let Some(callee) = Option::from(self.navigation.first_body(tree, at))
                .filter(|each| self.navigation.kind(tree, *each) == Kind::Node(Node::PathExpr))
            else {
                return CallTarget::Absent;
            };
            let Some(target) =
                Option::from(self.navigation.child(tree, callee, Kind::Node(Node::Path)))
                    .and_then(|path| Option::from(self.name(tree, symbols, path)))
            else {
                return CallTarget::Absent;
            };
            CallTarget::Target(Called { callee, target })
        } else {
            let FoundPosition::Found(callee) =
                self.navigation.child(tree, at, Kind::Node(Node::NameRef))
            else {
                return CallTarget::Absent;
            };
            let FoundSymbol::Found(target) = self.navigation.name_text(tree, callee) else {
                return CallTarget::Absent;
            };
            CallTarget::Target(Called { callee, target })
        }
    }
    fn attribute_target(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        attribute: Position,
    ) -> AttributeTarget {
        let FoundPosition::Found(meta) = self.navigation.first_node(tree, attribute) else {
            return AttributeTarget::Absent;
        };
        match self.navigation.kind(tree, meta) {
            Kind::Node(Node::CfgMeta) => AttributeTarget::Target(self.view.intern_derived(
                symbols,
                tree.source,
                NameText::from(CFG),
            )),
            Kind::Node(Node::CfgAttrMeta) => AttributeTarget::Target(self.view.intern_derived(
                symbols,
                tree.source,
                NameText::from(CFG_ATTR),
            )),
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => {
                let FoundPosition::Found(path) =
                    self.navigation.child(tree, meta, Kind::Node(Node::Path))
                else {
                    return AttributeTarget::Absent;
                };
                match self.name(tree, symbols, path) {
                    PathName::Named(symbol) => AttributeTarget::Target(symbol),
                    PathName::Absent => AttributeTarget::Absent,
                }
            }
        }
    }
    fn attribute_arguments(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        attribute: Position,
    ) -> Symbol {
        let arguments =
            Option::from(self.navigation.first_node(tree, attribute)).and_then(|meta| {
                if self.navigation.kind(tree, meta) == Kind::Node(Node::KeyValueMeta) {
                    let value = Option::from(self.navigation.node_after(
                        tree,
                        meta,
                        Kind::Token(Token::Eq),
                    ))?;
                    return Some((
                        self.navigation.start(tree, value),
                        self.navigation.end(tree, value),
                    ));
                }
                let delimited = Option::from(self.navigation.child(
                    tree,
                    meta,
                    Kind::Node(Node::TokenTree),
                ))
                .unwrap_or(meta);
                let mut tokens = self
                    .elements
                    .children(tree.elements, delimited)
                    .filter(|each| self.navigation.is_token(tree, *each) == Leaf::Token);
                let open =
                    tokens.find(|each| OPENERS.contains(&self.navigation.kind(tree, *each)))?;
                let close = tokens
                    .filter(|each| CLOSERS.contains(&self.navigation.kind(tree, *each)))
                    .last()?;
                Some((
                    self.navigation.end(tree, open),
                    self.navigation.start(tree, close),
                ))
            });
        match arguments {
            Some((from, to)) => self.view.intern_derived(
                symbols,
                tree.source,
                NameText::from(SymbolText::from((tree.source, from, to))),
            ),
            // A path-only attribute has an empty argument spelling, with no source range.
            None => self
                .view
                .intern_derived(symbols, tree.source, NameText::from(NO_ARGUMENTS)),
        }
    }
    fn passed(&self, tree: &Tree<'_>, argument: Position) -> Symbol {
        let mut current = argument;
        loop {
            match self.navigation.kind(tree, current) {
                Kind::Node(Node::PathExpr) => {
                    let FoundPosition::Found(path) =
                        self.navigation.child(tree, current, Kind::Node(Node::Path))
                    else {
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
                    if matches!(
                        self.navigation
                            .child(tree, current, Kind::Token(Token::Star)),
                        FoundPosition::Found(_)
                    ) => {}
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => {
                    return Symbol::NO_SYMBOL;
                }
            }
            match self.navigation.first_body(tree, current) {
                FoundPosition::Found(inner) => current = inner,
                FoundPosition::Absent => return Symbol::NO_SYMBOL,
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
                let PathName::Named(target) = self.name(&tree, symbols, at) else {
                    return None;
                };
                let owner = self.scopes.owner(&tree, at);
                Some(ReferenceRow {
                    occurrence: self.cells.node_id(tree.file, at),
                    owner,
                    target: self.view.cell(target, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: self.navigation.start(&tree, at),
                        end: self.navigation.end(&tree, at),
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
                let CallTarget::Target(call) = self.called(&tree, symbols, at) else {
                    return None;
                };
                let owner = self.scopes.owner(&tree, at);
                Some(StaticCallRow {
                    occurrence: self.cells.node_id(tree.file, call.callee),
                    owner,
                    target: self.view.cell(call.target, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: self.navigation.start(&tree, call.callee),
                        end: self.navigation.end(&tree, call.callee),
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
        std::iter::repeat(()).map_while(move |()| {
            let _span = &scope;
            loop {
                if let Some((callee, (ordinal, argument))) =
                    pending.as_mut().and_then(Iterator::next)
                {
                    let position =
                        Integer::from(i64::from(ryo_language::Count::from(ordinal).ordinal()));
                    let passed = self.passed(&tree, argument);
                    return Some(CallArgumentRow {
                        call: self.cells.node_id(tree.file, callee),
                        position,
                        expression: self.cells.node_id(tree.file, argument),
                        passes: self.view.cell(passed, symbols, tree.source, words),
                        file: tree.file,
                        span: ByteSpan {
                            start: self.navigation.start(&tree, argument),
                            end: self.navigation.end(&tree, argument),
                        },
                    });
                }
                let at = calls.next()?;
                let CallTarget::Target(call) = self.called(&tree, symbols, at) else {
                    continue;
                };
                let receiver = Option::from(self.navigation.first_body(&tree, at)).filter(|_| {
                    self.navigation.kind(&tree, at) == Kind::Node(Node::MethodCallExpr)
                });
                let arguments =
                    Option::from(self.navigation.child(&tree, at, Kind::Node(Node::ArgList)))
                        .into_iter()
                        .flat_map(move |list| self.elements.children(tree.elements, list))
                        .filter(move |each| {
                            self.navigation.is_token(&tree, *each) == Leaf::Node
                                && self.navigation.kind(&tree, *each) != Kind::Node(Node::Attr)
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
                let declaration = self.navigation.parent(&tree, at);
                if self.scopes.is_nameless_function(&tree, declaration) != Namelessness::Named {
                    return None;
                }
                let AttributeTarget::Target(target) = self.attribute_target(&tree, symbols, at)
                else {
                    return None;
                };
                let before = self
                    .elements
                    .children(tree.elements, declaration)
                    .take_while(|each| *each != at)
                    .filter(|each| self.navigation.kind(&tree, *each) == Kind::Node(Node::Attr))
                    .count();
                let ordinal = Integer::from(i64::from(ryo_language::Count::from(before).ordinal()));
                let arguments = self.attribute_arguments(&tree, symbols, at);
                Some(DecoratesRow {
                    occurrence: self.cells.node_id(tree.file, at),
                    declaration: self.cells.node_id(tree.file, declaration),
                    ordinal,
                    target: self.view.cell(target, symbols, tree.source, words),
                    arguments: self.view.cell(arguments, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: self.navigation.start(&tree, at),
                        end: self.navigation.end(&tree, at),
                    },
                })
            })
    }
}
