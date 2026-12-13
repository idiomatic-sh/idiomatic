//! Read Rust names and stream references, calls, arguments and attributes in syntax order.
//! A path name joins its segments with `::` and omits generic arguments.

use super::constants::{CFG, CFG_ATTR, CLOSERS, NO_ARGUMENTS, OPENERS, SEPARATOR};
use super::interface::ReadReferences as _;
use super::types::{Called, Singleness, Usage};
use crate::domain::file_view::interface::ReadFile;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::rust_syntax::interface::RustSyntax as _;
use crate::domain::scopes::types::Namelessness;
use crate::domain::syntax::service::kind_bits;

use crate::domain::syntax::types::{Containment, Kind, Leaf};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, CallArgumentRow, DecoratesRow, Dictionary, Integer, ReferenceRow, Rows,
    StaticCallRow, Tree,
};

/// Read references with the worker selected at the provider root.
#[derive(Clone, Debug)]
pub(crate) struct ReferencesService<V, I, E, N, T, S, C> {
    /// File traversal and cell conversion.
    reader: V,
    /// Worker measuring kit.
    instruments: I,
    /// Element traversal.
    elements: E,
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
    E: ryo_language::ElementReads,
    N: ryo_language::Names,
    T: ryo_language::SymbolTable,
    S: crate::domain::scopes::interface::ReadScopes,
    C: ryo_language::Cells,
> ReferencesService<V, I, E, N, T, S, C>
{
    /// Bind grammar and instrumentation once for this worker.
    #[must_use = "retain the selected reader"]
    pub(crate) const fn new(
        reader: V,
        instruments: I,
        elements: E,
        names: N,
        symbols: T,
        scopes: S,
        cells: C,
    ) -> Self {
        Self {
            reader,
            instruments,
            elements,
            names,
            symbols,
            scopes,
            cells,
        }
    }
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    E: ryo_language::ElementReads,
    N: ryo_language::Names,
    T: ryo_language::SymbolTable,
    S: crate::domain::scopes::interface::ReadScopes,
    C: ryo_language::Cells,
> super::interface::ReadReferences for ReferencesService<V, I, E, N, T, S, C>
{
    fn segments(
        &self,
        tree: &Tree<'_>,
        path: ryo_language::Position,
        each: &mut impl FnMut(ryo_language::Symbol),
    ) {
        let syntax = self.reader.syntax();
        if let Some(qualifier) = syntax.child(tree, path, Kind::Node(Node::Path)) {
            self.segments(tree, qualifier, each);
        }
        if let Some(name) = syntax
            .child(tree, path, Kind::Node(Node::PathSegment))
            .and_then(|segment| syntax.child(tree, segment, Kind::Node(Node::NameRef)))
            .and_then(|name| syntax.name_text(tree, name))
        {
            each(name);
        }
    }

    fn is_single(&self, tree: &Tree<'_>, path: ryo_language::Position) -> Singleness {
        let mut counted = 0_i32;
        self.segments(tree, path, &mut |_| counted += 1_i32);
        if counted == 1 {
            Singleness::Single
        } else {
            Singleness::Several
        }
    }

    fn name(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        path: ryo_language::Position,
    ) -> Option<ryo_language::Symbol> {
        let (mut counted, mut only) = (0_i32, ryo_language::NO_SYMBOL);
        self.segments(tree, path, &mut |segment| {
            counted += 1_i32;
            only = segment;
        });
        match counted {
            0 => None,
            1 => Some(only),
            _ => {
                let from = self.names.begin_name(symbols);
                let mut first = true;
                self.segments(tree, path, &mut |segment| {
                    if !first {
                        self.names
                            .push_text(symbols, ryo_language::NameText::from(SEPARATOR));
                    }
                    first = false;
                    self.names.push_name(symbols, tree.source, segment);
                });
                Some(self.names.end_name(symbols, tree.source, from))
            }
        }
    }

    fn is_written_use(&self, tree: &Tree<'_>, at: ryo_language::Position) -> Usage {
        let syntax = self.reader.syntax();
        if syntax.kind(tree, syntax.parent(tree, at)) != Kind::Node(Node::Path)
            && syntax.is_inside(tree, at, Kind::Node(Node::UseTree)) == Containment::Outside
        {
            Usage::Written
        } else {
            Usage::Skipped
        }
    }

    fn called(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> Option<Called> {
        let syntax = self.reader.syntax();
        if syntax.kind(tree, at) == Kind::Node(Node::CallExpr) {
            let callee = syntax
                .first_body(tree, at)
                .filter(|each| syntax.kind(tree, *each) == Kind::Node(Node::PathExpr))?;
            let target = syntax
                .child(tree, callee, Kind::Node(Node::Path))
                .and_then(|path| self.name(tree, symbols, path))?;
            Some(Called { callee, target })
        } else {
            let callee = syntax.child(tree, at, Kind::Node(Node::NameRef))?;
            Some(Called {
                callee,
                target: syntax.name_text(tree, callee)?,
            })
        }
    }

    fn attribute_target(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        attribute: ryo_language::Position,
    ) -> Option<ryo_language::Symbol> {
        let syntax = self.reader.syntax();
        let meta = syntax.first_node(tree, attribute)?;
        match syntax.kind(tree, meta) {
            Kind::Node(Node::CfgMeta) => Some(self.symbols.intern_derived(
                symbols,
                tree.source,
                ryo_language::NameText::from(CFG),
            )),
            Kind::Node(Node::CfgAttrMeta) => Some(self.symbols.intern_derived(
                symbols,
                tree.source,
                ryo_language::NameText::from(CFG_ATTR),
            )),
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => {
                let path = syntax.child(tree, meta, Kind::Node(Node::Path))?;
                self.name(tree, symbols, path)
            }
        }
    }

    fn attribute_arguments(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        attribute: ryo_language::Position,
    ) -> ryo_language::Symbol {
        let syntax = self.reader.syntax();
        let arguments = syntax.first_node(tree, attribute).and_then(|meta| {
            if syntax.kind(tree, meta) == Kind::Node(Node::KeyValueMeta) {
                let value = syntax.node_after(tree, meta, Kind::Token(Token::Eq))?;
                return Some((syntax.start(tree, value), syntax.end(tree, value)));
            }
            let delimited = syntax
                .child(tree, meta, Kind::Node(Node::TokenTree))
                .unwrap_or(meta);
            let mut tokens = self
                .elements
                .children(tree.elements, delimited)
                .filter(|each| syntax.is_token(tree, *each) == Leaf::Token);
            let open = tokens.find(|each| OPENERS.contains(&syntax.kind(tree, *each)))?;
            let close = tokens
                .filter(|each| CLOSERS.contains(&syntax.kind(tree, *each)))
                .last()?;
            Some((syntax.end(tree, open), syntax.start(tree, close)))
        });
        match arguments {
            Some((from, to)) => syntax.written(tree, symbols, from, to),
            // A path-only attribute has an empty argument spelling, with no source range.
            None => self.symbols.intern_derived(
                symbols,
                tree.source,
                ryo_language::NameText::from(NO_ARGUMENTS),
            ),
        }
    }

    fn attribute_ordinal(
        &self,
        tree: &Tree<'_>,
        declaration: ryo_language::Position,
        attribute: ryo_language::Position,
    ) -> ryo_language::ChildOrdinal {
        let before = self
            .elements
            .children(tree.elements, declaration)
            .take_while(|each| *each != attribute)
            .filter(|each| self.reader.syntax().kind(tree, *each) == Kind::Node(Node::Attr))
            .count();
        ryo_language::ChildOrdinal::from(u32::try_from(before).unwrap_or(u32::MAX))
    }

    fn arguments_of<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        call: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a {
        let syntax = self.reader.syntax();
        let receiver = syntax
            .first_body(tree, call)
            .filter(|_| syntax.kind(tree, call) == Kind::Node(Node::MethodCallExpr));
        receiver.into_iter().chain(
            syntax
                .child(tree, call, Kind::Node(Node::ArgList))
                .into_iter()
                .flat_map(move |list| {
                    self.elements
                        .children(tree.elements, list)
                        .filter(move |each| {
                            syntax.is_token(tree, *each) == Leaf::Node
                                && syntax.kind(tree, *each) != Kind::Node(Node::Attr)
                        })
                }),
        )
    }

    fn passed(&self, tree: &Tree<'_>, argument: ryo_language::Position) -> ryo_language::Symbol {
        let syntax = self.reader.syntax();
        let mut current = argument;
        loop {
            match syntax.kind(tree, current) {
                Kind::Node(Node::PathExpr) => {
                    let (mut counted, mut only) = (0_i32, ryo_language::NO_SYMBOL);
                    if let Some(path) = syntax.child(tree, current, Kind::Node(Node::Path)) {
                        self.segments(tree, path, &mut |segment| {
                            counted += 1_i32;
                            only = segment;
                        });
                    }
                    return if counted == 1 {
                        only
                    } else {
                        ryo_language::NO_SYMBOL
                    };
                }
                Kind::Node(Node::RefExpr | Node::ParenExpr) => {}
                Kind::Node(Node::PrefixExpr)
                    if syntax
                        .child(tree, current, Kind::Token(Token::Star))
                        .is_some() => {}
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => return ryo_language::NO_SYMBOL,
            }
            match syntax.first_body(tree, current) {
                Some(inner) => current = inner,
                None => return ryo_language::NO_SYMBOL,
            }
        }
    }
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    E: ryo_language::ElementReads,
    N: ryo_language::Names,
    T: ryo_language::SymbolTable,
    S: crate::domain::scopes::interface::ReadScopes,
    C: ryo_language::Cells,
> super::interface::References for ReferencesService<V, I, E, N, T, S, C>
{
    fn reference_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ReferenceRow>,
    ) {
        let syntax = self.reader.syntax();
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ReferenceWriter.reference_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let path_kind = kind_bits(Kind::Node(Node::Path));
        for at in self
            .reader
            .visited(tree.elements, VisitScope::WithExpansions)
        {
            if self.reader.element_kind(tree.elements, at) != path_kind {
                continue;
            }
            if self.is_written_use(&tree, at) != Usage::Written {
                continue;
            }
            let Some(target) = self.name(&tree, symbols, at) else {
                continue;
            };
            let owner = self.scopes.owner(&tree, at);
            rows.write(ReferenceRow {
                occurrence: self.cells.node_id(tree.file, at),
                owner: self.reader.cell(owner, symbols, tree.source, words),
                target: self.reader.cell(target, symbols, tree.source, words),
                file: tree.file,
                span: ByteSpan {
                    start: syntax.start(&tree, at),
                    end: syntax.end(&tree, at),
                },
            });
        }
        self.instruments.leave(start_point, &[]);
    }
    fn static_call_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<StaticCallRow>,
    ) {
        let syntax = self.reader.syntax();
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ReferenceWriter.static_call_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            kind_bits(Kind::Node(Node::CallExpr)),
            kind_bits(Kind::Node(Node::MethodCallExpr)),
        ];
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.reader.element_kind(tree.elements, at)) {
                continue;
            }
            let Some(call) = self.called(&tree, symbols, at) else {
                continue;
            };
            let owner = self.scopes.owner(&tree, at);
            rows.write(StaticCallRow {
                occurrence: self.cells.node_id(tree.file, call.callee),
                owner: self.reader.cell(owner, symbols, tree.source, words),
                target: self.reader.cell(call.target, symbols, tree.source, words),
                file: tree.file,
                span: ByteSpan {
                    start: syntax.start(&tree, call.callee),
                    end: syntax.end(&tree, call.callee),
                },
            });
        }
        self.instruments.leave(start_point, &[]);
    }
    fn call_argument_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<CallArgumentRow>,
    ) {
        let syntax = self.reader.syntax();
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ReferenceWriter.call_argument_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            kind_bits(Kind::Node(Node::CallExpr)),
            kind_bits(Kind::Node(Node::MethodCallExpr)),
        ];
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.reader.element_kind(tree.elements, at)) {
                continue;
            }
            let Some(call) = self.called(&tree, symbols, at) else {
                continue;
            };
            for (ordinal, argument) in self.arguments_of(&tree, at).enumerate() {
                let position = Integer::from(i64::from(u32::try_from(ordinal).unwrap_or(u32::MAX)));
                let passed = self.passed(&tree, argument);
                rows.write(CallArgumentRow {
                    call: self.cells.node_id(tree.file, call.callee),
                    position,
                    expression: self.cells.node_id(tree.file, argument),
                    passes: self.reader.cell(passed, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: syntax.start(&tree, argument),
                        end: syntax.end(&tree, argument),
                    },
                });
            }
        }
        self.instruments.leave(start_point, &[]);
    }
    fn decorates_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<DecoratesRow>,
    ) {
        let syntax = self.reader.syntax();
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ReferenceWriter.decorates_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let attr_kind = kind_bits(Kind::Node(Node::Attr));
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if self.reader.element_kind(tree.elements, at) != attr_kind {
                continue;
            }
            let declaration = syntax.parent(&tree, at);
            if self.scopes.is_nameless_function(&tree, declaration) != Namelessness::Named {
                continue;
            }
            let Some(target) = self.attribute_target(&tree, symbols, at) else {
                continue;
            };
            let ordinal = Integer::from(i64::from(u32::from(self.attribute_ordinal(
                &tree,
                declaration,
                at,
            ))));
            let arguments = self.attribute_arguments(&tree, symbols, at);
            rows.write(DecoratesRow {
                occurrence: self.cells.node_id(tree.file, at),
                declaration: self.cells.node_id(tree.file, declaration),
                ordinal,
                target: self.reader.cell(target, symbols, tree.source, words),
                arguments: self.reader.cell(arguments, symbols, tree.source, words),
                file: tree.file,
                span: ByteSpan {
                    start: syntax.start(&tree, at),
                    end: syntax.end(&tree, at),
                },
            });
        }
        self.instruments.leave(start_point, &[]);
    }
}
