//! Read Rust declarations and stream their rows in syntax order.

use super::constants::{NAME_LIKE_CONSTANT, VARIABLE};
use super::interface::Declarations;
use super::types::DeclarationWriter;
use crate::domain::bindings::interface::Bindings as _;
use crate::domain::bindings::service::BindingsService;
use crate::domain::bindings::types::PossibleConstant;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::implementations::interface::Implementations as _;
use crate::domain::implementations::service::ImplementationsService;
use crate::domain::nodes::types::Node;
use crate::domain::references::interface::References as _;
use crate::domain::references::service::ReferencesService;
use crate::domain::refinements::interface::Refinements as _;
use crate::domain::refinements::service::RefinementsService;
use crate::domain::refinements::types::Declared;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::types::Offspring;
use crate::domain::tokens::types::Token;

use super::constants::{MANY, NAMED};
use super::types::{Declaration, Implementation, Supertrait};

use crate::domain::bindings::types::{Constness, LetPattern};

use crate::domain::references::types::Singleness;

use crate::domain::syntax::service::{
    ancestors, child, end, has_child, is_token, kind, kind_bits, name_text, parent, start,
};
use crate::domain::syntax::service::{first_node, interned, is_type};
use crate::domain::syntax::types::{Kind, Leaf, Typeness};
use ryo_language::{
    Cells as _, DefinesRow, Dictionary, ElementReads as _, InheritsRow, Missing, ReportText, Rows,
    Tree,
};

/// What a declaration is under the shared closed set of kinds every language answers in.
#[must_use = "discarding the returned value drops computed data"]
fn declaration_kind(declared: Declared) -> ryo_language::DeclarationKind {
    use ryo_language::DeclarationKind as Kind;
    match declared {
        Declared::Function => Kind::Function,
        Declared::Struct | Declared::Union => Kind::Struct,
        Declared::Enum => Kind::Enum,
        Declared::Trait => Kind::Trait,
        Declared::Variable | Declared::Static => Kind::Variable,
        Declared::Const => Kind::Constant,
        Declared::Module => Kind::Namespace,
        Declared::TypeAlias => Kind::TypeAlias,
        Declared::MacroRules | Declared::Macro => Kind::Macro,
        Declared::Method | Declared::AssociatedFunction => Kind::Method,
        Declared::Variant => Kind::EnumMember,
        Declared::Field | Declared::TupleField => Kind::Property,
        Declared::TypeParameter | Declared::LifetimeParameter | Declared::ConstParameter => {
            Kind::TypeParameter
        }
        Declared::Use | Declared::ExternCrate => Kind::Import,
        Declared::Implementation => Kind::Implementation,
        Declared::Label => Kind::Label,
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
fn written(
    tree: &Tree<'_>,
    declared: Declared,
    named: ryo_language::Position,
) -> Option<Declaration> {
    Some(Declaration {
        declared,
        name: name_text(tree, named)?,
        named,
        from: start(tree, named),
        to: end(tree, named),
    })
}

/// The name a leaf of a `use` tree binds, and what it declares: its `as` name, else its last
/// segment, else, for `self`, the module the enclosing tree names. A glob binds no name of its
/// own, a group is no leaf, and `as _` binds none.
fn imported(tree: &Tree<'_>, node: ryo_language::Position) -> Option<Declaration> {
    if child(tree, node, Kind::Node(Node::UseTreeList)).is_some()
        || child(tree, node, Kind::Token(Token::Star)).is_some()
    {
        return None;
    }
    if let Some(rename) = child(tree, node, Kind::Node(Node::Rename)) {
        return written(
            tree,
            Declared::Use,
            child(tree, rename, Kind::Node(Node::Name))?,
        );
    }
    let segment = child(
        tree,
        child(tree, node, Kind::Node(Node::Path))?,
        Kind::Node(Node::PathSegment),
    )?;
    let mut name = child(tree, segment, Kind::Node(Node::NameRef))?;
    if ryo_language::ElementReads::children(&ryo_language::ElementReadsService, tree.elements, name)
        .any(|token| {
            (is_token(tree, token) == Leaf::Token)
                && kind(tree, token) == Kind::Token(Token::SelfKw)
        })
    {
        let outer =
            ancestors(tree, node).find(|each| kind(tree, *each) == Kind::Node(Node::UseTree))?;
        name = child(
            tree,
            child(
                tree,
                child(tree, outer, Kind::Node(Node::Path))?,
                Kind::Node(Node::PathSegment),
            )?,
            Kind::Node(Node::NameRef),
        )?;
    }
    written(tree, Declared::Use, name)
}

/// What the node at `at` declares, when it declares a name.
fn declaration(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    at: ryo_language::Position,
) -> Option<Declaration> {
    let element = kind(tree, at);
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
        let name = child(tree, at, Kind::Node(Node::Name))?;
        if BindingsService.looks_like_constant(tree, name) == Constness::Constant {
            return None;
        }
        return written(tree, Declared::Variable, name);
    }
    if element == Kind::Node(Node::Fn) {
        let declared = if kind(tree, parent(tree, at)) == Kind::Node(Node::AssocItemList) {
            let receives = child(tree, at, Kind::Node(Node::ParamList))
                .is_some_and(|list| child(tree, list, Kind::Node(Node::SelfParam)).is_some());
            if receives {
                Declared::Method
            } else {
                Declared::AssociatedFunction
            }
        } else {
            Declared::Function
        };
        return written(tree, declared, child(tree, at, Kind::Node(Node::Name))?);
    }
    if element == Kind::Node(Node::TupleField) {
        let index = ryo_language::ElementReads::children(
            &ryo_language::ElementReadsService,
            tree.elements,
            parent(tree, at),
        )
        .filter(|each| is_token(tree, *each) == Leaf::Node)
        .position(|each| each == at)?;
        return Some(Declaration {
            declared: Declared::TupleField,
            name: number(
                tree,
                symbols,
                ryo_language::ChildOrdinal::from(u32::try_from(index).unwrap_or(u32::MAX)),
            ),
            named: at,
            from: start(tree, at),
            to: end(tree, at),
        });
    }
    if element == Kind::Node(Node::Label) {
        return written(
            tree,
            Declared::Label,
            child(tree, at, Kind::Node(Node::Lifetime))?,
        );
    }
    if element == Kind::Node(Node::LifetimeParam) {
        return written(
            tree,
            Declared::LifetimeParameter,
            child(tree, at, Kind::Node(Node::Lifetime))?,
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
        let name = match child(tree, at, Kind::Node(Node::Rename)) {
            Some(rename) => child(tree, rename, Kind::Node(Node::Name))?,
            None => child(tree, at, Kind::Node(Node::NameRef))?,
        };
        return written(tree, Declared::ExternCrate, name);
    }
    written(
        tree,
        named_kind(element)?,
        child(tree, at, Kind::Node(Node::Name))?,
    )
}

/// The name of a whole number, written out in decimal, with nothing allocated.
fn number(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    ordinal: ryo_language::ChildOrdinal,
) -> ryo_language::Symbol {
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
        return ryo_language::NO_SYMBOL;
    };
    let Ok(text) = std::str::from_utf8(written) else {
        return ryo_language::NO_SYMBOL;
    };
    ryo_language::SymbolTable::intern_derived(
        &ryo_language::SymbolTableService,
        symbols,
        tree.source,
        ryo_language::NameText::from(text),
    )
}

/// The element a declaration is known by: a binding by where its name is, any other declaration by where it starts.
#[must_use = "discarding the returned value drops computed data"]
fn identity(declaration: &Declaration, at: ryo_language::Position) -> ryo_language::Position {
    if declaration.declared == Declared::Variable {
        declaration.named
    } else {
        at
    }
}

/// The name of what a declaration is, in Rust's own words: its refinement.
fn refined(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    declaration: &Declaration,
) -> ryo_language::Symbol {
    interned(
        tree,
        symbols,
        RefinementsService.refinement_name(declaration.declared),
    )
}

/// Where a declaration's name is written.
#[must_use = "discarding the returned value drops computed data"]
fn declaration_span(declaration: &Declaration) -> ryo_language::ByteSpan {
    ryo_language::ByteSpan {
        start: declaration.from,
        end: declaration.to,
    }
}

/// The path a type is, when it is a path type.
fn path_of(tree: &Tree<'_>, ty: ryo_language::Position) -> Option<ryo_language::Position> {
    if kind(tree, ty) == Kind::Node(Node::PathType) {
        child(tree, ty, Kind::Node(Node::Path))
    } else {
        None
    }
}

/// The name of the path the type at `ty` is, when it is a path that writes a name.
fn named(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    ty: ryo_language::Position,
) -> Option<ryo_language::Symbol> {
    ReferencesService.name(tree, symbols, path_of(tree, ty)?)
}

/// The bound positions of the trait at `at` that may name a supertrait.
fn supertrait_bounds<'a>(
    tree: &'a Tree<'a>,
    at: ryo_language::Position,
) -> impl Iterator<Item = ryo_language::Position> + 'a {
    child(tree, at, Kind::Node(Node::TypeBoundList))
        .into_iter()
        .flat_map(move |bounds| {
            ryo_language::ElementReads::children(
                &ryo_language::ElementReadsService,
                tree.elements,
                bounds,
            )
            .filter(move |each| kind(tree, *each) == Kind::Node(Node::TypeBound))
        })
}

/// The supertrait named by `bound`, when it writes a path.
fn supertrait(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    bound: ryo_language::Position,
) -> Option<Supertrait> {
    let contract = first_node(tree, bound)?;
    Some(Supertrait {
        contract,
        target: named(tree, symbols, contract)?,
    })
}

/// What the file declares once by the name `name`, a `struct` or an `enum`: the first time it is asked, the file is read for them
/// once and the count of each name is noted. A name declared twice is declared by neither.
fn declared_once(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    name: ryo_language::Symbol,
) -> Option<ryo_language::Position> {
    if ryo_language::Notes::has_noted_words(&ryo_language::NotesService, symbols)
        == ryo_language::Noted::Nothing
    {
        ryo_language::Notes::note_word(
            &ryo_language::NotesService,
            symbols,
            ryo_language::CellWord::from(0),
        );
        for at in
            ryo_language::ElementReads::positions(&ryo_language::ElementReadsService, tree.elements)
        {
            if !matches!(kind(tree, at), Kind::Node(Node::Struct | Node::Enum)) {
                continue;
            }
            let Some(declared) =
                child(tree, at, Kind::Node(Node::Name)).and_then(|each| name_text(tree, each))
            else {
                continue;
            };
            let before =
                ryo_language::Notes::note_of(&ryo_language::NotesService, symbols, declared);
            ryo_language::Notes::set_note(
                &ryo_language::NotesService,
                symbols,
                declared,
                if before == ryo_language::NameNote::from(0) {
                    ryo_language::NameNote::from(u32::from(at) + 1)
                } else {
                    MANY
                },
            );
        }
    }
    let recorded = ryo_language::Notes::note_of(&ryo_language::NotesService, symbols, name);
    if recorded == ryo_language::NameNote::from(0) || recorded == MANY {
        None
    } else {
        Some(ryo_language::Position::from(u32::from(recorded) - 1))
    }
}

/// The trait the `impl` at `at` implements, written before its `for`: what inherits it is the declaration of the type it is
/// implemented for when that is a plain name the file declares once, otherwise (a type of another file or crate, a generic parameter, a
/// reference, a slice) the `impl` itself.
fn implementation(
    tree: &Tree<'_>,
    symbols: &mut ryo_language::Symbols,
    at: ryo_language::Position,
) -> Option<Implementation> {
    let written_for = child(tree, at, Kind::Token(Token::ForKw))?;
    let before =
        ryo_language::ElementReads::children(&ryo_language::ElementReadsService, tree.elements, at)
            .take_while(|each| *each != written_for)
            .find(|each| is_type(tree, *each) == Typeness::Type)?;
    let after =
        ryo_language::ElementReads::children(&ryo_language::ElementReadsService, tree.elements, at)
            .skip_while(|each| *each != written_for)
            .find(|each| is_type(tree, *each) == Typeness::Type)?;
    let target = named(tree, symbols, before)?;
    let mut only = ryo_language::NO_SYMBOL;
    if let Some(path) = path_of(tree, after)
        .filter(|path| ReferencesService.is_single(tree, *path) == Singleness::Single)
    {
        ReferencesService.segments(tree, path, &mut |segment| only = segment);
    }
    Some(Implementation {
        contract: before,
        target,
        declaration: declared_once(tree, symbols, only).unwrap_or(at),
    })
}

/// Stateless service implementing `Declarations`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct DeclarationsService;

impl Declarations for DeclarationsService {
    type Writer<'i, I: ryo_language::Instruments + 'i> = DeclarationWriter<'i, I>;

    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments,
    {
        DeclarationWriter { instruments }
    }

    fn declaration_kind(&self, declared: Declared) -> ryo_language::DeclarationKind {
        declaration_kind(declared)
    }

    fn named_kind(&self, node: Kind) -> Option<Declared> {
        named_kind(node)
    }

    fn imported(&self, tree: &Tree<'_>, node: ryo_language::Position) -> Option<Declaration> {
        imported(tree, node)
    }

    fn declaration(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> Option<Declaration> {
        declaration(tree, symbols, at)
    }

    fn identity(
        &self,
        declaration: &Declaration,
        at: ryo_language::Position,
    ) -> ryo_language::Position {
        identity(declaration, at)
    }

    fn refined(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        declaration: &Declaration,
    ) -> ryo_language::Symbol {
        refined(tree, symbols, declaration)
    }

    fn declaration_span(&self, declaration: &Declaration) -> ryo_language::ByteSpan {
        declaration_span(declaration)
    }

    fn supertrait_bounds<'a>(
        &self,
        tree: &'a Tree<'a>,
        at: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a {
        supertrait_bounds(tree, at)
    }

    fn supertrait(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        bound: ryo_language::Position,
    ) -> Option<Supertrait> {
        supertrait(tree, symbols, bound)
    }

    fn implementation(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> Option<Implementation> {
        implementation(tree, symbols, at)
    }
}

impl<I: ryo_language::Instruments> super::interface::WriteDeclarations
    for DeclarationWriter<'_, I>
{
    fn defines_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<DefinesRow>,
    ) {
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DeclarationWriter.defines_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            kind_bits(Kind::Node(Node::Struct)),
            kind_bits(Kind::Node(Node::Enum)),
            kind_bits(Kind::Node(Node::Variant)),
            kind_bits(Kind::Node(Node::RecordField)),
            kind_bits(Kind::Node(Node::Trait)),
            kind_bits(Kind::Node(Node::Const)),
            kind_bits(Kind::Node(Node::Static)),
            kind_bits(Kind::Node(Node::Module)),
            kind_bits(Kind::Node(Node::TypeAlias)),
            kind_bits(Kind::Node(Node::Union)),
            kind_bits(Kind::Node(Node::MacroRules)),
            kind_bits(Kind::Node(Node::MacroDef)),
            kind_bits(Kind::Node(Node::TypeParam)),
            kind_bits(Kind::Node(Node::ConstParam)),
            kind_bits(Kind::Node(Node::LetStmt)),
            kind_bits(Kind::Node(Node::IdentPat)),
            kind_bits(Kind::Node(Node::Fn)),
            kind_bits(Kind::Node(Node::TupleField)),
            kind_bits(Kind::Node(Node::LifetimeParam)),
            kind_bits(Kind::Node(Node::UseTree)),
            kind_bits(Kind::Node(Node::ExternCrate)),
            kind_bits(Kind::Node(Node::Impl)),
            kind_bits(Kind::Node(Node::Label)),
        ];
        for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&ryo_language::ElementReadsService.kind_at(tree.elements, at)) {
                continue;
            }
            match DeclarationsService.declaration(&tree, symbols, at) {
                Some(declared) => {
                    let refinement = DeclarationsService.refined(&tree, symbols, &declared);
                    let owner = ScopesService.owner(&tree, at);
                    rows.write(DefinesRow {
                        id: ryo_language::CellsService
                            .node_id(tree.file, DeclarationsService.identity(&declared, at)),
                        kind: DeclarationsService.declaration_kind(declared.declared),
                        refinement: FileViewService.cell(refinement, symbols, tree.source, words),
                        name: FileViewService.cell(declared.name, symbols, tree.source, words),
                        owner: FileViewService.cell(owner, symbols, tree.source, words),
                        file: tree.file,
                        span: DeclarationsService.declaration_span(&declared),
                    });
                }
                None => {
                    if BindingsService.names_a_possible_constant(&tree, at)
                        == PossibleConstant::Possible
                    {
                        rows.partial(
                            ReportText::from(NAME_LIKE_CONSTANT),
                            Missing::Kind(VARIABLE),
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
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DeclarationWriter.inherits_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            kind_bits(Kind::Node(Node::Trait)),
            kind_bits(Kind::Node(Node::Impl)),
        ];
        for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&ryo_language::ElementReadsService.kind_at(tree.elements, at)) {
                continue;
            }
            if kind(&tree, at) == Kind::Node(Node::Trait) {
                if has_child(&tree, at, Kind::Node(Node::Name)) != Offspring::Has {
                    continue;
                }
                for raw_bound in DeclarationsService.supertrait_bounds(&tree, at) {
                    let Some(bound) = DeclarationsService.supertrait(&tree, symbols, raw_bound)
                    else {
                        continue;
                    };
                    rows.write(InheritsRow {
                        occurrence: ryo_language::CellsService.node_id(tree.file, bound.contract),
                        declaration: ryo_language::CellsService.node_id(tree.file, at),
                        target: FileViewService.cell(bound.target, symbols, tree.source, words),
                        file: tree.file,
                        span: ryo_language::ByteSpan {
                            start: start(&tree, bound.contract),
                            end: end(&tree, bound.contract),
                        },
                    });
                }
            } else {
                let Some(implemented) = DeclarationsService.implementation(&tree, symbols, at)
                else {
                    continue;
                };
                rows.write(InheritsRow {
                    occurrence: ryo_language::CellsService.node_id(tree.file, implemented.contract),
                    declaration: ryo_language::CellsService
                        .node_id(tree.file, implemented.declaration),
                    target: FileViewService.cell(implemented.target, symbols, tree.source, words),
                    file: tree.file,
                    span: ryo_language::ByteSpan {
                        start: start(&tree, implemented.contract),
                        end: end(&tree, implemented.contract),
                    },
                });
            }
        }
        self.instruments.leave(start_point, &[]);
    }
}
