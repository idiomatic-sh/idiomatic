//! Read Rust declarations and stream their rows in syntax order.
use super::constants::{NAME_LIKE_CONSTANT, NAMED};
use super::interface::{Declarations, WriteDeclarations};
use super::types::{Declaration, DeclarationReaders, Implementation};
use crate::domain::bindings::interface::Bindings as _;
use crate::domain::bindings::service::BindingsService;
use crate::domain::bindings::types::{Constness, LetPattern, PossibleConstant};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::implementations::interface::{Implementations as _, Index as _};
use crate::domain::implementations::service::ImplementationsService;
use crate::domain::nodes::types::Node;
use crate::domain::references::interface::ReferencesServicePort;
use crate::domain::refinements::interface::RefinementsServicePort;
use crate::domain::refinements::types::Declared;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types::{Kind, Leaf, Offspring, Typeness};
use crate::domain::syntax::{service as syntax, types as syntax_types};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Cells, ChildOrdinal, DeclarationKind, DefinesRow, Dictionary, ElementReads,
    ElementReadsService, InheritsRow, Instruments, Missing, NameText, PointName, Position,
    ReportText, Rows, Symbol, SymbolTable, SymbolTableService, Symbols, Tree,
};

/// What a declaration is under the shared closed set of kinds every language answers in.
#[must_use = "discarding the returned value drops computed data"]
fn declaration_kind(declared: Declared) -> DeclarationKind {
    match declared {
        Declared::Function => DeclarationKind::Function,
        Declared::Struct | Declared::Union => DeclarationKind::Struct,
        Declared::Enum => DeclarationKind::Enum,
        Declared::Trait => DeclarationKind::Trait,
        Declared::Variable | Declared::Static => DeclarationKind::Variable,
        Declared::Const => DeclarationKind::Constant,
        Declared::Module => DeclarationKind::Namespace,
        Declared::TypeAlias => DeclarationKind::TypeAlias,
        Declared::MacroRules | Declared::Macro => DeclarationKind::Macro,
        Declared::Method | Declared::AssociatedFunction => DeclarationKind::Method,
        Declared::Variant => DeclarationKind::EnumMember,
        Declared::Field | Declared::TupleField => DeclarationKind::Property,
        Declared::TypeParameter | Declared::LifetimeParameter | Declared::ConstParameter => {
            DeclarationKind::TypeParameter
        }
        Declared::Use | Declared::ExternCrate => DeclarationKind::Import,
        Declared::Implementation => DeclarationKind::Implementation,
        Declared::Label => DeclarationKind::Label,
    }
}

/// What a node that declares its own `NAME` declares.
fn named_kind(node: Kind) -> Option<Declared> {
    NAMED
        .iter()
        .find(|(each, _)| *each == node)
        .map(|(_, declared)| *declared)
}

/// A declaration whose name is the node `named`, written where it is.
fn written(tree: &Tree<'_>, declared: Declared, named: Position) -> Option<Declaration> {
    Some(Declaration {
        declared,
        name: syntax::name_text(tree, named)?,
        named,
        from: syntax::start(tree, named),
        to: syntax::end(tree, named),
    })
}

/// The name a leaf of a `use` tree binds, and what it declares: its `as` name, else its last
/// segment, else, for `self`, the module the enclosing tree names. A glob binds no name of its
/// own, a group is no leaf, and `as _` binds none.
fn imported(tree: &Tree<'_>, node: Position) -> Option<Declaration> {
    if syntax::child(tree, node, Kind::Node(Node::UseTreeList)).is_some()
        || syntax::child(tree, node, Kind::Token(Token::Star)).is_some()
    {
        return None;
    }
    if let Some(rename) = syntax::child(tree, node, Kind::Node(Node::Rename)) {
        return written(
            tree,
            Declared::Use,
            syntax::child(tree, rename, Kind::Node(Node::Name))?,
        );
    }
    let segment = syntax::child(
        tree,
        syntax::child(tree, node, Kind::Node(Node::Path))?,
        Kind::Node(Node::PathSegment),
    )?;
    let mut name = syntax::child(tree, segment, Kind::Node(Node::NameRef))?;
    if ElementReads::children(&ElementReadsService, tree.elements, name).any(|token| {
        (syntax::is_token(tree, token) == Leaf::Token)
            && syntax::kind(tree, token) == Kind::Token(Token::SelfKw)
    }) {
        let outer = syntax::ancestors(tree, node)
            .find(|each| syntax::kind(tree, *each) == Kind::Node(Node::UseTree))?;
        name = syntax::child(
            tree,
            syntax::child(
                tree,
                syntax::child(tree, outer, Kind::Node(Node::Path))?,
                Kind::Node(Node::PathSegment),
            )?,
            Kind::Node(Node::NameRef),
        )?;
    }
    written(tree, Declared::Use, name)
}

/// What the node at `at` declares, when it declares a name.
fn declaration(tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> Option<Declaration> {
    let element = syntax::kind(tree, at);
    if element == Kind::Node(Node::LetStmt) {
        return written(
            tree,
            Declared::Variable,
            BindingsService.bound_name(tree, at)?,
        );
    }
    // A name bound by a destructuring `let`, unless it is written as a constant is: it may be one.
    if element == Kind::Node(Node::IdentPat) {
        if BindingsService.in_let_pattern(tree, at) == LetPattern::Outside {
            return None;
        }
        let name = syntax::child(tree, at, Kind::Node(Node::Name))?;
        if BindingsService.looks_like_constant(tree, name) == Constness::Constant {
            return None;
        }
        return written(tree, Declared::Variable, name);
    }
    if element == Kind::Node(Node::Fn) {
        let declared =
            if syntax::kind(tree, syntax::parent(tree, at)) == Kind::Node(Node::AssocItemList) {
                let receives =
                    syntax::child(tree, at, Kind::Node(Node::ParamList)).is_some_and(|list| {
                        syntax::child(tree, list, Kind::Node(Node::SelfParam)).is_some()
                    });
                if receives {
                    Declared::Method
                } else {
                    Declared::AssociatedFunction
                }
            } else {
                Declared::Function
            };
        return written(
            tree,
            declared,
            syntax::child(tree, at, Kind::Node(Node::Name))?,
        );
    }
    if element == Kind::Node(Node::TupleField) {
        let index = ElementReads::children(
            &ElementReadsService,
            tree.elements,
            syntax::parent(tree, at),
        )
        .filter(|each| syntax::is_token(tree, *each) == Leaf::Node)
        .position(|each| each == at)?;
        return Some(Declaration {
            declared: Declared::TupleField,
            name: number(
                tree,
                symbols,
                ChildOrdinal::from(u32::try_from(index).unwrap_or(u32::MAX)),
            ),
            named: at,
            from: syntax::start(tree, at),
            to: syntax::end(tree, at),
        });
    }
    if element == Kind::Node(Node::Label) {
        return written(
            tree,
            Declared::Label,
            syntax::child(tree, at, Kind::Node(Node::Lifetime))?,
        );
    }
    if element == Kind::Node(Node::LifetimeParam) {
        return written(
            tree,
            Declared::LifetimeParameter,
            syntax::child(tree, at, Kind::Node(Node::Lifetime))?,
        );
    }
    if element == Kind::Node(Node::UseTree) {
        return imported(tree, at);
    }
    if element == Kind::Node(Node::Impl) {
        return ImplementationsService
            .implemented(tree, symbols, at)
            .map(|header| Declaration {
                declared: Declared::Implementation,
                name: header.name,
                named: at,
                from: header.from,
                to: header.to,
            });
    }
    if element == Kind::Node(Node::ExternCrate) {
        let name = match syntax::child(tree, at, Kind::Node(Node::Rename)) {
            Some(rename) => syntax::child(tree, rename, Kind::Node(Node::Name))?,
            None => syntax::child(tree, at, Kind::Node(Node::NameRef))?,
        };
        return written(tree, Declared::ExternCrate, name);
    }
    written(
        tree,
        named_kind(element)?,
        syntax::child(tree, at, Kind::Node(Node::Name))?,
    )
}

/// The name of a whole number, written out in decimal, with nothing allocated.
fn number(tree: &Tree<'_>, symbols: &mut Symbols, ordinal: ChildOrdinal) -> Symbol {
    let mut value = u32::from(ordinal);
    let mut digits = [0_u8; 20];
    let mut used = 0;
    // Written from the last slot back, one digit a slot, until the value is spent.
    for (slot, count) in digits.iter_mut().rev().zip(1..) {
        *slot = b'0' + u8::try_from(value % 10).unwrap_or(0);
        value /= 10;
        used = count;
        if value == 0 {
            break;
        }
    }
    // All slots written above are ASCII digits. Never intern an empty field name
    // if an invalid range or encoding is produced.
    let Some(written) = digits.get(digits.len() - used..) else {
        return Symbol::NO_SYMBOL;
    };
    let Ok(text) = std::str::from_utf8(written) else {
        return Symbol::NO_SYMBOL;
    };
    SymbolTable::intern_derived(
        &SymbolTableService,
        symbols,
        tree.source,
        NameText::from(text),
    )
}

/// The element a declaration is known by: a binding by where its name is, any other declaration by where it starts.
#[must_use = "discarding the returned value drops computed data"]
fn identity(declaration: &Declaration, at: Position) -> Position {
    if declaration.declared == Declared::Variable {
        declaration.named
    } else {
        at
    }
}

/// Where a declaration's name is written.
#[must_use = "discarding the returned value drops computed data"]
fn declaration_span(declaration: &Declaration) -> ByteSpan {
    ByteSpan {
        start: declaration.from,
        end: declaration.to,
    }
}

/// The path a type is, when it is a path type.
fn path_of(tree: &Tree<'_>, ty: Position) -> Option<Position> {
    if syntax::kind(tree, ty) == Kind::Node(Node::PathType) {
        syntax::child(tree, ty, Kind::Node(Node::Path))
    } else {
        None
    }
}

/// The bound positions of the trait at `at` that may name a supertrait.
fn supertrait_bounds<'a>(tree: &'a Tree<'a>, at: Position) -> impl Iterator<Item = Position> + 'a {
    syntax::child(tree, at, Kind::Node(Node::TypeBoundList))
        .into_iter()
        .flat_map(move |bounds| {
            ElementReads::children(&ElementReadsService, tree.elements, bounds)
                .filter(move |each| syntax::kind(tree, *each) == Kind::Node(Node::TypeBound))
        })
}

/// Stateless service implementing `Declarations`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct DeclarationsService;

impl Declarations for DeclarationsService {
    fn declaration_kind(&self, declared: Declared) -> DeclarationKind {
        declaration_kind(declared)
    }

    fn named_kind(&self, node: Kind) -> Option<Declared> {
        named_kind(node)
    }

    fn imported(&self, tree: &Tree<'_>, node: Position) -> Option<Declaration> {
        imported(tree, node)
    }

    fn declaration(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        at: Position,
    ) -> Option<Declaration> {
        declaration(tree, symbols, at)
    }

    fn identity(&self, declaration: &Declaration, at: Position) -> Position {
        identity(declaration, at)
    }

    fn declaration_span(&self, declaration: &Declaration) -> ByteSpan {
        declaration_span(declaration)
    }

    fn supertrait_bounds<'a>(
        &self,
        tree: &'a Tree<'a>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        supertrait_bounds(tree, at)
    }
}

/// Streams the requested rows using this worker's file view.
#[derive(Clone, Debug)]
pub(crate) struct DeclarationWriter<I, V, E, C, T, S, R, P> {
    /// The provider recorder.
    instruments: I,
    /// Walked file traversal and cell conversion.
    view: V,
    /// Read the syntax elements visited by the file view.
    elements: E,
    /// Encode node identifiers.
    cells: C,
    /// Interpret Rust syntax for this family of rows.
    readers: DeclarationReaders<T, P>,
    /// Find the scope enclosing each row.
    scopes: S,
    /// Resolve declaration spellings for this worker.
    refinements: R,
}

impl<I: Instruments, V, E, C, T, S, R, P> DeclarationWriter<I, V, E, C, T, S, R, P> {
    /// Bind the recorder and file view once per worker.
    pub(crate) const fn new(
        instruments: I,
        view: V,
        elements: E,
        cells: C,
        readers: DeclarationReaders<T, P>,
        scopes: S,
        refinements: R,
    ) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            readers,
            scopes,
            refinements,
        }
    }
}

impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    T: Declarations,
    P: ReferencesServicePort,
    S: ScopesServicePort,
    R: RefinementsServicePort<Instruments = I>,
> WriteDeclarations for DeclarationWriter<I, V, E, C, T, S, R, P>
{
    /// The trait the `impl` at `at` implements, written before its `for`: what inherits it is the declaration of the type it is
    /// implemented for when that is a plain name the file declares once, otherwise (a type of another file or crate, a generic parameter, a
    /// reference, a slice) the `impl` itself.
    fn implementation(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        at: Position,
    ) -> Option<Implementation> {
        let written_for = syntax::child(tree, at, Kind::Token(Token::ForKw))?;
        let before = ElementReads::children(&self.elements, tree.elements, at)
            .take_while(|each| *each != written_for)
            .find(|each| syntax::is_type(tree, *each) == Typeness::Type)?;
        let after = ElementReads::children(&self.elements, tree.elements, at)
            .skip_while(|each| *each != written_for)
            .find(|each| syntax::is_type(tree, *each) == Typeness::Type)?;
        let target = self
            .readers
            .references
            .name(tree, symbols, path_of(tree, before)?)?;
        let only = path_of(tree, after)
            .and_then(|path| {
                let mut parts = self.readers.references.segments(tree, path);
                let first = parts.next()?;
                parts.next().is_none().then_some(first)
            })
            .unwrap_or(Symbol::NO_SYMBOL);
        Some(Implementation {
            contract: before,
            target,
            declaration: ImplementationsService
                .index(&self.instruments)
                .declared_once(tree, symbols, only)
                .unwrap_or(at),
        })
    }

    fn defines_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<DefinesRow>,
    ) {
        let start_point = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(DeclarationWriter.defines_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            syntax_types::kind_bits(Kind::Node(Node::Struct)),
            syntax_types::kind_bits(Kind::Node(Node::Enum)),
            syntax_types::kind_bits(Kind::Node(Node::Variant)),
            syntax_types::kind_bits(Kind::Node(Node::RecordField)),
            syntax_types::kind_bits(Kind::Node(Node::Trait)),
            syntax_types::kind_bits(Kind::Node(Node::Const)),
            syntax_types::kind_bits(Kind::Node(Node::Static)),
            syntax_types::kind_bits(Kind::Node(Node::Module)),
            syntax_types::kind_bits(Kind::Node(Node::TypeAlias)),
            syntax_types::kind_bits(Kind::Node(Node::Union)),
            syntax_types::kind_bits(Kind::Node(Node::MacroRules)),
            syntax_types::kind_bits(Kind::Node(Node::MacroDef)),
            syntax_types::kind_bits(Kind::Node(Node::TypeParam)),
            syntax_types::kind_bits(Kind::Node(Node::ConstParam)),
            syntax_types::kind_bits(Kind::Node(Node::LetStmt)),
            syntax_types::kind_bits(Kind::Node(Node::IdentPat)),
            syntax_types::kind_bits(Kind::Node(Node::Fn)),
            syntax_types::kind_bits(Kind::Node(Node::TupleField)),
            syntax_types::kind_bits(Kind::Node(Node::LifetimeParam)),
            syntax_types::kind_bits(Kind::Node(Node::UseTree)),
            syntax_types::kind_bits(Kind::Node(Node::ExternCrate)),
            syntax_types::kind_bits(Kind::Node(Node::Impl)),
            syntax_types::kind_bits(Kind::Node(Node::Label)),
        ];
        for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.elements.kind_at(tree.elements, at)) {
                continue;
            }
            match self.readers.syntax.declaration(&tree, symbols, at) {
                Some(declared) => {
                    let refinement = syntax::interned(
                        &tree,
                        symbols,
                        self.refinements.refinement_name(declared.declared),
                    );
                    let owner = self.scopes.owner(&tree, at);
                    rows.write(DefinesRow {
                        id: self
                            .cells
                            .node_id(tree.file, self.readers.syntax.identity(&declared, at)),
                        kind: self.readers.syntax.declaration_kind(declared.declared),
                        refinement: self.view.cell(refinement, symbols, tree.source, words),
                        name: self.view.cell(declared.name, symbols, tree.source, words),
                        owner,
                        file: tree.file,
                        span: self.readers.syntax.declaration_span(&declared),
                    });
                }
                None => {
                    if BindingsService.names_a_possible_constant(&tree, at)
                        == PossibleConstant::Possible
                    {
                        rows.partial(
                            ReportText::from(NAME_LIKE_CONSTANT),
                            Missing::Kind(<&str>::from(DeclarationKind::Variable).into()),
                        );
                    }
                }
            }
        }
        self.instruments.leave(start_point, &[]);
    }
    fn inherits_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<InheritsRow>,
    ) {
        let start_point = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(DeclarationWriter.inherits_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            syntax_types::kind_bits(Kind::Node(Node::Trait)),
            syntax_types::kind_bits(Kind::Node(Node::Impl)),
        ];
        for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.elements.kind_at(tree.elements, at)) {
                continue;
            }
            if syntax::kind(&tree, at) == Kind::Node(Node::Trait) {
                if syntax::has_child(&tree, at, Kind::Node(Node::Name)) != Offspring::Has {
                    continue;
                }
                for raw_bound in self.readers.syntax.supertrait_bounds(&tree, at) {
                    let Some(contract) = syntax::first_node(&tree, raw_bound) else {
                        continue;
                    };
                    let Some(target) = path_of(&tree, contract)
                        .and_then(|path| self.readers.references.name(&tree, symbols, path))
                    else {
                        continue;
                    };
                    rows.write(InheritsRow {
                        occurrence: self.cells.node_id(tree.file, contract),
                        declaration: self.cells.node_id(tree.file, at),
                        target: self.view.cell(target, symbols, tree.source, words),
                        file: tree.file,
                        span: ByteSpan {
                            start: syntax::start(&tree, contract),
                            end: syntax::end(&tree, contract),
                        },
                    });
                }
            } else {
                let Some(implemented) = self.implementation(&tree, symbols, at) else {
                    continue;
                };
                rows.write(InheritsRow {
                    occurrence: self.cells.node_id(tree.file, implemented.contract),
                    declaration: self.cells.node_id(tree.file, implemented.declaration),
                    target: self
                        .view
                        .cell(implemented.target, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: syntax::start(&tree, implemented.contract),
                        end: syntax::end(&tree, implemented.contract),
                    },
                });
            }
        }
        self.instruments.leave(start_point, &[]);
    }
}
