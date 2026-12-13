//! Read Rust declarations and stream their rows in syntax order.

use super::constants::{NAME_LIKE_CONSTANT, VARIABLE};
use super::interface::Declarations;
use super::types::DeclarationParts;
use crate::domain::bindings::types::PossibleConstant;
use crate::domain::file_view::interface::ReadFile;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::refinements::types::Declared;
use crate::domain::syntax::types::Offspring;
use crate::domain::tokens::types::Token;

use super::constants::NAMED;
use super::types::{Declaration, Implementation, Supertrait};

use crate::domain::bindings::types::{Constness, LetPattern};

use crate::domain::references::types::Singleness;

use crate::domain::syntax::service::{
    ancestors, child, end, has_child, is_token, kind, kind_bits, name_text, parent, start,
};
use crate::domain::syntax::service::{first_node, interned, is_type};
use crate::domain::syntax::types::{Kind, Leaf, Typeness};
use ryo_language::{DefinesRow, Dictionary, InheritsRow, Missing, ReportText, Rows, Tree};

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

/// The element a declaration is known by: a binding by where its name is, any other declaration by where it starts.
#[must_use = "discarding the returned value drops computed data"]
fn identity(declaration: &Declaration, at: ryo_language::Position) -> ryo_language::Position {
    if declaration.declared == Declared::Variable {
        declaration.named
    } else {
        at
    }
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

/// Read declarations with the selected syntax services.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DeclarationsService<E, T, B, R, H> {
    /// Element traversal.
    elements: E,
    /// Symbol table operations.
    symbols: T,
    /// Pattern and parameter reader.
    bindings: B,
    /// Path and call reader.
    references: R,
    /// Implementation headers.
    implementations: H,
}
impl<
    E: ryo_language::ElementReads,
    T: ryo_language::SymbolTable,
    B: crate::domain::bindings::interface::Bindings,
    R: crate::domain::references::interface::References,
    H: crate::domain::implementations::interface::Implementations,
> DeclarationsService<E, T, B, R, H>
{
    /// Bind the readers selected for this worker.
    #[must_use = "keep the selected worker"]
    pub(crate) const fn new(
        elements: E,
        symbols: T,
        bindings: B,
        references: R,
        implementations: H,
    ) -> Self {
        Self {
            elements,
            symbols,
            bindings,
            references,
            implementations,
        }
    }
    /// The name of a whole number, written out in decimal, with nothing allocated.
    fn number(
        &self,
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
        self.symbols
            .intern_derived(symbols, tree.source, ryo_language::NameText::from(text))
    }
}
impl<
    E: ryo_language::ElementReads,
    T: ryo_language::SymbolTable,
    B: crate::domain::bindings::interface::Bindings,
    R: crate::domain::references::interface::References,
    H: crate::domain::implementations::interface::Implementations,
> Declarations for DeclarationsService<E, T, B, R, H>
{
    fn declaration_kind(&self, declared: Declared) -> ryo_language::DeclarationKind {
        declaration_kind(declared)
    }

    fn named_kind(&self, node: Kind) -> Option<Declared> {
        named_kind(node)
    }

    fn imported(&self, tree: &Tree<'_>, node: ryo_language::Position) -> Option<Declaration> {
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
        if self.elements.children(tree.elements, name).any(|token| {
            (is_token(tree, token) == Leaf::Token)
                && kind(tree, token) == Kind::Token(Token::SelfKw)
        }) {
            let outer = ancestors(tree, node)
                .find(|each| kind(tree, *each) == Kind::Node(Node::UseTree))?;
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

    fn declaration(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> Option<Declaration> {
        let element = kind(tree, at);
        if element == Kind::Node(Node::LetStmt) {
            return written(
                tree,
                Declared::Variable,
                self.bindings.bound_name(tree, at)?,
            );
        }
        // A name bound by a destructuring `let`, unless it is written as a constant is: it may be one.
        if element == Kind::Node(Node::IdentPat) {
            if self.bindings.in_let_pattern(tree, at) == LetPattern::Outside {
                return None;
            }
            let name = child(tree, at, Kind::Node(Node::Name))?;
            if self.bindings.looks_like_constant(tree, name) == Constness::Constant {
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
            let index = self
                .elements
                .children(tree.elements, parent(tree, at))
                .filter(|each| is_token(tree, *each) == Leaf::Node)
                .position(|each| each == at)?;
            return Some(Declaration {
                declared: Declared::TupleField,
                name: self.number(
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
            return self.imported(tree, at);
        }
        if element == Kind::Node(Node::Impl) {
            return self
                .implementations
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

    fn identity(
        &self,
        declaration: &Declaration,
        at: ryo_language::Position,
    ) -> ryo_language::Position {
        identity(declaration, at)
    }

    fn declaration_span(&self, declaration: &Declaration) -> ryo_language::ByteSpan {
        declaration_span(declaration)
    }

    fn supertrait_bounds<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        at: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a {
        child(tree, at, Kind::Node(Node::TypeBoundList))
            .into_iter()
            .flat_map(move |bounds| {
                self.elements
                    .children(tree.elements, bounds)
                    .filter(move |each| kind(tree, *each) == Kind::Node(Node::TypeBound))
            })
    }

    fn supertrait(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        bound: ryo_language::Position,
    ) -> Option<Supertrait> {
        let contract = first_node(tree, bound)?;
        Some(Supertrait {
            contract,
            target: self
                .references
                .name(tree, symbols, path_of(tree, contract)?)?,
        })
    }
}

/// Stream declarations from the selected file reader.
pub(crate) struct DeclarationWriter<V, I, D, B, R, S, C, F, X> {
    /// File traversal and cell conversion.
    reader: V,
    /// Worker measuring kit.
    instruments: I,
    /// Declaration reader.
    declarations: D,
    /// Pattern and parameter reader.
    bindings: B,
    /// Path and call reader.
    references: R,
    /// Lexical ownership.
    scopes: S,
    /// Node identities.
    cells: C,
    /// Rust declaration vocabulary.
    refinements: F,
    /// Unique type declarations.
    index: X,
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    D: Declarations,
    B: crate::domain::bindings::interface::Bindings,
    R: crate::domain::references::interface::References,
    S: crate::domain::scopes::interface::Scopes,
    C: ryo_language::Cells,
    F: crate::domain::refinements::interface::Refinements,
    X: crate::domain::implementations::interface::Index,
> DeclarationWriter<V, I, D, B, R, S, C, F, X>
{
    /// Bind the readers selected for this worker.
    #[must_use = "keep the selected worker"]
    pub(crate) fn new(
        reader: V,
        instruments: I,
        parts: DeclarationParts<D, B, R, S, C, F, X>,
    ) -> Self {
        Self {
            reader,
            instruments,
            declarations: parts.declarations,
            bindings: parts.bindings,
            references: parts.references,
            scopes: parts.scopes,
            cells: parts.cells,
            refinements: parts.refinements,
            index: parts.index,
        }
    }
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    D: Declarations,
    B: crate::domain::bindings::interface::Bindings,
    R: crate::domain::references::interface::References,
    S: crate::domain::scopes::interface::Scopes,
    C: ryo_language::Cells,
    F: crate::domain::refinements::interface::Refinements,
    X: crate::domain::implementations::interface::Index,
> crate::domain::file_view::interface::WriteDeclarations
    for DeclarationWriter<V, I, D, B, R, S, C, F, X>
{
    fn defines_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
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
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.reader.element_kind(tree.elements, at)) {
                continue;
            }
            match self.declarations.declaration(&tree, symbols, at) {
                Some(declared) => {
                    let refinement = interned(
                        &tree,
                        symbols,
                        self.refinements.refinement_name(declared.declared),
                    );
                    let owner = self.scopes.owner(&tree, at);
                    rows.write(DefinesRow {
                        id: self
                            .cells
                            .node_id(tree.file, self.declarations.identity(&declared, at)),
                        kind: self.declarations.declaration_kind(declared.declared),
                        refinement: self.reader.cell(refinement, symbols, tree.source, words),
                        name: self.reader.cell(declared.name, symbols, tree.source, words),
                        owner: self.reader.cell(owner, symbols, tree.source, words),
                        file: tree.file,
                        span: self.declarations.declaration_span(&declared),
                    });
                }
                None => {
                    if self.bindings.names_a_possible_constant(&tree, at)
                        == PossibleConstant::Possible
                    {
                        rows.partial(
                            ReportText::from(NAME_LIKE_CONSTANT),
                            Missing::Kind(VARIABLE.into()),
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
        words: &mut Dictionary<impl ryo_language::Instruments>,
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
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.reader.element_kind(tree.elements, at)) {
                continue;
            }
            if kind(&tree, at) == Kind::Node(Node::Trait) {
                if has_child(&tree, at, Kind::Node(Node::Name)) != Offspring::Has {
                    continue;
                }
                for raw_bound in self.declarations.supertrait_bounds(&tree, at) {
                    let Some(bound) = self.declarations.supertrait(&tree, symbols, raw_bound)
                    else {
                        continue;
                    };
                    rows.write(InheritsRow {
                        occurrence: self.cells.node_id(tree.file, bound.contract),
                        declaration: self.cells.node_id(tree.file, at),
                        target: self.reader.cell(bound.target, symbols, tree.source, words),
                        file: tree.file,
                        span: ryo_language::ByteSpan {
                            start: start(&tree, bound.contract),
                            end: end(&tree, bound.contract),
                        },
                    });
                }
            } else {
                // The trait precedes `for`, the implementing type follows it.
                let Some(written_for) = child(&tree, at, Kind::Token(Token::ForKw)) else {
                    continue;
                };
                let Some(before) = self
                    .reader
                    .child_positions(tree.elements, at)
                    .take_while(|each| *each != written_for)
                    .find(|each| is_type(&tree, *each) == Typeness::Type)
                else {
                    continue;
                };
                let Some(after) = self
                    .reader
                    .child_positions(tree.elements, at)
                    .skip_while(|each| *each != written_for)
                    .find(|each| is_type(&tree, *each) == Typeness::Type)
                else {
                    continue;
                };
                let Some(target) = path_of(&tree, before)
                    .and_then(|path| self.references.name(&tree, symbols, path))
                else {
                    continue;
                };
                let mut only = ryo_language::NO_SYMBOL;
                if let Some(path) = path_of(&tree, after)
                    .filter(|path| self.references.is_single(&tree, *path) == Singleness::Single)
                {
                    self.references
                        .segments(&tree, path, &mut |segment| only = segment);
                }
                // Attribute the edge to a uniquely declared type, otherwise to the impl itself.
                let implemented = Implementation {
                    contract: before,
                    target,
                    declaration: self.index.declared_once(&tree, symbols, only).unwrap_or(at),
                };
                rows.write(InheritsRow {
                    occurrence: self.cells.node_id(tree.file, implemented.contract),
                    declaration: self.cells.node_id(tree.file, implemented.declaration),
                    target: self
                        .reader
                        .cell(implemented.target, symbols, tree.source, words),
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
