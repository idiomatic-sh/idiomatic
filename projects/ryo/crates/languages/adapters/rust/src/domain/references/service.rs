//! Read Rust names and stream references, calls, arguments and attributes in syntax order.
//! A path name joins its segments with `::` and omits generic arguments.

use super::constants::{CFG, CFG_ATTR, CLOSERS, NO_ARGUMENTS, OPENERS, SEPARATOR};
use super::interface::References;
use super::types::{Called, ReferenceWriter, Singleness, Usage};
use crate::domain::file_view::interface::ReadFile as _;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::scopes::types::Namelessness;
use crate::domain::syntax::service::{
    child, end, first_body, first_node, is_inside, is_token, kind, kind_bits, name_text,
    node_after, parent, start, written,
};
use crate::domain::syntax::types::{Containment, Kind, Leaf};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, CallArgumentRow, Cells as _, CellsService, DecoratesRow, Dictionary,
    ElementReads as _, Integer, ReferenceRow, Rows, StaticCallRow, Tree,
};

/// Gives `each` the text of every segment of the path at `path`, in source order: the qualifier's
/// first. A segment that is no name (`<T as Trait>`) has none.
fn segments(
    tree: &Tree<'_>,
    path: ryo_language::Position,
    each: &mut impl FnMut(ryo_language::Symbol),
) {
    if let Some(qualifier) = child(tree, path, Kind::Node(Node::Path)) {
        segments(tree, qualifier, each);
    }
    if let Some(name) = child(tree, path, Kind::Node(Node::PathSegment))
        .and_then(|segment| child(tree, segment, Kind::Node(Node::NameRef)))
        .and_then(|name| name_text(tree, name))
    {
        each(name);
    }
}

/// Whether the path at `path` writes exactly one name.
#[must_use = "discarding the returned value drops computed data"]
fn is_single(tree: &Tree<'_>, path: ryo_language::Position) -> Singleness {
    let mut counted = 0_i32;
    segments(tree, path, &mut |_| counted += 1_i32);
    if counted == 1 {
        Singleness::Single
    } else {
        Singleness::Several
    }
}

/// The name of the path at `path`, its segments joined with `::`; nothing for a path that writes none.
fn name(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    path: ryo_language::Position,
) -> Option<ryo_language::Symbol> {
    let (mut counted, mut only) = (0_i32, ryo_language::NO_SYMBOL);
    segments(tree, path, &mut |segment| {
        counted += 1_i32;
        only = segment;
    });
    match counted {
        0 => None,
        1 => Some(only),
        _ => {
            let from = ryo_language::Names::begin_name(&ryo_language::NamesService, symbols);
            let mut first = true;
            segments(tree, path, &mut |segment| {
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
            });
            Some(ryo_language::Names::end_name(
                &ryo_language::NamesService,
                symbols,
                tree.source,
                from,
            ))
        }
    }
}

/// Whether the path at `at` is a use of a name: `a::b::c` parses as nested qualifier paths, and only the outermost is a reference, and
/// the paths of a `use` are imports.
#[must_use = "discarding the returned value drops computed data"]
fn is_written_use(tree: &Tree<'_>, at: ryo_language::Position) -> Usage {
    if kind(tree, parent(tree, at)) != Kind::Node(Node::Path)
        && is_inside(tree, at, Kind::Node(Node::UseTree)) == Containment::Outside
    {
        Usage::Written
    } else {
        Usage::Skipped
    }
}

/// What the call at `at` calls: the path written out as its callee, or the name a method is called by.
fn called(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    at: ryo_language::Position,
) -> Option<Called> {
    if kind(tree, at) == Kind::Node(Node::CallExpr) {
        let callee =
            first_body(tree, at).filter(|each| kind(tree, *each) == Kind::Node(Node::PathExpr))?;
        let target = child(tree, callee, Kind::Node(Node::Path))
            .and_then(|path| name(tree, symbols, path))?;
        Some(Called { callee, target })
    } else {
        let callee = child(tree, at, Kind::Node(Node::NameRef))?;
        Some(Called {
            callee,
            target: name_text(tree, callee)?,
        })
    }
}

/// The name an attribute is written with: the path it names, or `cfg` and `cfg_attr` for the two the parser reads apart.
fn attribute_target(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    attribute: ryo_language::Position,
) -> Option<ryo_language::Symbol> {
    let meta = first_node(tree, attribute)?;
    match kind(tree, meta) {
        Kind::Node(Node::CfgMeta) => Some(ryo_language::SymbolTable::intern_derived(
            &ryo_language::SymbolTableService,
            symbols,
            tree.source,
            ryo_language::NameText::from(CFG),
        )),
        Kind::Node(Node::CfgAttrMeta) => Some(ryo_language::SymbolTable::intern_derived(
            &ryo_language::SymbolTableService,
            symbols,
            tree.source,
            ryo_language::NameText::from(CFG_ATTR),
        )),
        Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => {
            let path = child(tree, meta, Kind::Node(Node::Path))?;
            name(tree, symbols, path)
        }
    }
}

/// The arguments the attribute at `attribute` passes, as written: what its delimiters hold (`Clone, Debug` of `#[derive(Clone, Debug)]`,
/// `test` of `#[cfg(test)]`), the value of `#[name = value]`, or nothing for an attribute that is only a path.
fn attribute_arguments(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    attribute: ryo_language::Position,
) -> ryo_language::Symbol {
    let arguments = first_node(tree, attribute).and_then(|meta| {
        if kind(tree, meta) == Kind::Node(Node::KeyValueMeta) {
            let value = node_after(tree, meta, Kind::Token(Token::Eq))?;
            return Some((start(tree, value), end(tree, value)));
        }
        let delimited = child(tree, meta, Kind::Node(Node::TokenTree)).unwrap_or(meta);
        let mut tokens = ryo_language::ElementReads::children(
            &ryo_language::ElementReadsService,
            tree.elements,
            delimited,
        )
        .filter(|each| is_token(tree, *each) == Leaf::Token);
        let open = tokens.find(|each| OPENERS.contains(&kind(tree, *each)))?;
        let close = tokens
            .filter(|each| CLOSERS.contains(&kind(tree, *each)))
            .last()?;
        Some((end(tree, open), start(tree, close)))
    });
    match arguments {
        Some((from, to)) => written(tree, symbols, from, to),
        // A path-only attribute has an empty argument spelling, with no source range.
        None => ryo_language::SymbolTable::intern_derived(
            &ryo_language::SymbolTableService,
            symbols,
            tree.source,
            ryo_language::NameText::from(NO_ARGUMENTS),
        ),
    }
}

/// The place of the attribute at `attribute` among the attributes of `declaration`.
#[must_use = "discarding the returned value drops computed data"]
fn attribute_ordinal(
    tree: &Tree<'_>,
    declaration: ryo_language::Position,
    attribute: ryo_language::Position,
) -> ryo_language::ChildOrdinal {
    let before = ryo_language::ElementReads::children(
        &ryo_language::ElementReadsService,
        tree.elements,
        declaration,
    )
    .take_while(|each| *each != attribute)
    .filter(|each| kind(tree, *each) == Kind::Node(Node::Attr))
    .count();
    ryo_language::ChildOrdinal::from(u32::try_from(before).unwrap_or(u32::MAX))
}

/// The arguments the call at `call` hands its callee, in the order of the callee's parameters: the receiver of a method call, which
/// its `self` parameter takes, then the arguments in the parentheses.
fn arguments_of<'a>(
    tree: &'a Tree<'a>,
    call: ryo_language::Position,
) -> impl Iterator<Item = ryo_language::Position> + 'a {
    let receiver =
        first_body(tree, call).filter(|_| kind(tree, call) == Kind::Node(Node::MethodCallExpr));
    receiver.into_iter().chain(
        child(tree, call, Kind::Node(Node::ArgList))
            .into_iter()
            .flat_map(move |list| {
                ryo_language::ElementReads::children(
                    &ryo_language::ElementReadsService,
                    tree.elements,
                    list,
                )
                .filter(move |each| {
                    is_token(tree, *each) == Leaf::Node
                        && kind(tree, *each) != Kind::Node(Node::Attr)
                })
            }),
    )
}

/// The name the argument at `argument` hands on: the one name it writes, behind a reference, a dereference or parentheses; the
/// unknown value when it is anything else (a call, a field, a literal, a path of several names).
#[must_use = "discarding the returned value drops computed data"]
fn passed(tree: &Tree<'_>, argument: ryo_language::Position) -> ryo_language::Symbol {
    let mut current = argument;
    loop {
        match kind(tree, current) {
            Kind::Node(Node::PathExpr) => {
                let (mut counted, mut only) = (0_i32, ryo_language::NO_SYMBOL);
                if let Some(path) = child(tree, current, Kind::Node(Node::Path)) {
                    segments(tree, path, &mut |segment| {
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
                if child(tree, current, Kind::Token(Token::Star)).is_some() => {}
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => return ryo_language::NO_SYMBOL,
        }
        match first_body(tree, current) {
            Some(inner) => current = inner,
            None => return ryo_language::NO_SYMBOL,
        }
    }
}

/// Stateless service implementing `References`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ReferencesService;

impl References for ReferencesService {
    type Writer<'i, I: ryo_language::Instruments + 'i> = ReferenceWriter<'i, I>;

    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments,
    {
        ReferenceWriter { instruments }
    }

    fn segments(
        &self,
        tree: &Tree<'_>,
        path: ryo_language::Position,
        each: &mut impl FnMut(ryo_language::Symbol),
    ) {
        segments(tree, path, each);
    }

    fn is_single(&self, tree: &Tree<'_>, path: ryo_language::Position) -> Singleness {
        is_single(tree, path)
    }

    fn name(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        path: ryo_language::Position,
    ) -> Option<ryo_language::Symbol> {
        name(tree, symbols, path)
    }

    fn is_written_use(&self, tree: &Tree<'_>, at: ryo_language::Position) -> Usage {
        is_written_use(tree, at)
    }

    fn called(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> Option<Called> {
        called(tree, symbols, at)
    }

    fn attribute_target(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        attribute: ryo_language::Position,
    ) -> Option<ryo_language::Symbol> {
        attribute_target(tree, symbols, attribute)
    }

    fn attribute_arguments(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        attribute: ryo_language::Position,
    ) -> ryo_language::Symbol {
        attribute_arguments(tree, symbols, attribute)
    }

    fn attribute_ordinal(
        &self,
        tree: &Tree<'_>,
        declaration: ryo_language::Position,
        attribute: ryo_language::Position,
    ) -> ryo_language::ChildOrdinal {
        attribute_ordinal(tree, declaration, attribute)
    }

    fn arguments_of<'a>(
        &self,
        tree: &'a Tree<'a>,
        call: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a {
        arguments_of(tree, call)
    }

    fn passed(&self, tree: &Tree<'_>, argument: ryo_language::Position) -> ryo_language::Symbol {
        passed(tree, argument)
    }
}

impl<I: ryo_language::Instruments> super::interface::WriteReferences for ReferenceWriter<'_, I> {
    fn reference_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ReferenceRow>,
    ) {
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ReferenceWriter.reference_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let path_kind = kind_bits(Kind::Node(Node::Path));
        for at in
            ryo_language::ElementReadsService.visited(tree.elements, VisitScope::WithExpansions)
        {
            if ryo_language::ElementReadsService.kind_at(tree.elements, at) != path_kind {
                continue;
            }
            if ReferencesService.is_written_use(&tree, at) != Usage::Written {
                continue;
            }
            let Some(target) = ReferencesService.name(&tree, symbols, at) else {
                continue;
            };
            let owner = ScopesService.owner(&tree, at);
            rows.write(ReferenceRow {
                occurrence: CellsService.node_id(tree.file, at),
                owner: ryo_language::ElementReadsService.cell(owner, symbols, tree.source, words),
                target: ryo_language::ElementReadsService.cell(target, symbols, tree.source, words),
                file: tree.file,
                span: ByteSpan {
                    start: start(&tree, at),
                    end: end(&tree, at),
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
        for at in ryo_language::ElementReadsService.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&ryo_language::ElementReadsService.kind_at(tree.elements, at)) {
                continue;
            }
            let Some(call) = ReferencesService.called(&tree, symbols, at) else {
                continue;
            };
            let owner = ScopesService.owner(&tree, at);
            rows.write(StaticCallRow {
                occurrence: CellsService.node_id(tree.file, call.callee),
                owner: ryo_language::ElementReadsService.cell(owner, symbols, tree.source, words),
                target: ryo_language::ElementReadsService.cell(
                    call.target,
                    symbols,
                    tree.source,
                    words,
                ),
                file: tree.file,
                span: ByteSpan {
                    start: start(&tree, call.callee),
                    end: end(&tree, call.callee),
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
        for at in ryo_language::ElementReadsService.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&ryo_language::ElementReadsService.kind_at(tree.elements, at)) {
                continue;
            }
            let Some(call) = ReferencesService.called(&tree, symbols, at) else {
                continue;
            };
            for (ordinal, argument) in ReferencesService.arguments_of(&tree, at).enumerate() {
                let position = Integer::from(i64::from(u32::try_from(ordinal).unwrap_or(u32::MAX)));
                let passed = ReferencesService.passed(&tree, argument);
                rows.write(CallArgumentRow {
                    call: CellsService.node_id(tree.file, call.callee),
                    position,
                    expression: CellsService.node_id(tree.file, argument),
                    passes: ryo_language::ElementReadsService.cell(
                        passed,
                        symbols,
                        tree.source,
                        words,
                    ),
                    file: tree.file,
                    span: ByteSpan {
                        start: start(&tree, argument),
                        end: end(&tree, argument),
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
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ReferenceWriter.decorates_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let attr_kind = kind_bits(Kind::Node(Node::Attr));
        for at in ryo_language::ElementReadsService.visited(tree.elements, VisitScope::OwnOnly) {
            if ryo_language::ElementReadsService.kind_at(tree.elements, at) != attr_kind {
                continue;
            }
            let declaration = parent(&tree, at);
            if ScopesService.is_nameless_function(&tree, declaration) != Namelessness::Named {
                continue;
            }
            let Some(target) = ReferencesService.attribute_target(&tree, symbols, at) else {
                continue;
            };
            let ordinal = Integer::from(i64::from(u32::from(ReferencesService.attribute_ordinal(
                &tree,
                declaration,
                at,
            ))));
            let arguments = ReferencesService.attribute_arguments(&tree, symbols, at);
            rows.write(DecoratesRow {
                occurrence: CellsService.node_id(tree.file, at),
                declaration: CellsService.node_id(tree.file, declaration),
                ordinal,
                target: ryo_language::ElementReadsService.cell(target, symbols, tree.source, words),
                arguments: ryo_language::ElementReadsService.cell(
                    arguments,
                    symbols,
                    tree.source,
                    words,
                ),
                file: tree.file,
                span: ByteSpan {
                    start: start(&tree, at),
                    end: end(&tree, at),
                },
            });
        }
        self.instruments.leave(start_point, &[]);
    }
}
