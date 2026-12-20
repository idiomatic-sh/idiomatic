//! Read Rust declarations and stream their rows in syntax order.
use super::constants::NAME_LIKE_CONSTANT;
use super::constants::NAMED;
use super::types::Declaration;
use super::types::DeclarationReaders;
use super::types::FoundDeclaration;
use super::types::Implementation;
use super::types::ImplementationMatch;
use super::types::IncompleteDeclaration;
use super::types::NamedKind;
use crate::domain::bindings::types::Constness;
use crate::domain::bindings::types::LetPattern;
use crate::domain::bindings::types::PossibleConstant;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FileParts;
use crate::domain::file_view::types::VisitScope;
use crate::domain::navigation::types::FoundPosition;
use crate::domain::nodes::types::Node;
use crate::domain::references::interface::ReferencesServicePort;
use crate::domain::refinements::interface::RefinementsServicePort;
use crate::domain::refinements::types::Declared;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Leaf;
use crate::domain::syntax::types::Offspring;
use crate::domain::syntax::types::Typeness;
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort as Cells;
use ryo_language::ChildOrdinal;
use ryo_language::DeclarationKind;
use ryo_language::DefinesRow;
use ryo_language::Dictionary;
use ryo_language::InheritsRow;
use ryo_language::Instruments;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::ReportText;
use ryo_language::TableOrdinal;

use ryo_language::Symbol;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::element_reads::types::Tree;

use super::interface::DeclarationsServicePort;
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::implementations::interface::ImplementationsServicePort;
use crate::domain::implementations::types::ImplHeader;
use crate::domain::navigation::interface::NavigationServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
/// Rust declarations and their worker-bound policies.
#[derive(Clone)]
pub(super) struct DeclarationsService<I, V, E, C, X, B, P, A, S, R> {
    /// Worker recorder.
    instruments: I,
    /// Visited file and symbol access.
    view: V,
    /// Typed syntax element reader.
    elements: E,
    /// Catalog cell encoder.
    cells: C,
    /// Implementation declarations.
    implementations: X,
    /// Pattern bindings.
    bindings: B,
    /// Resolve name references.
    references: P,
    /// Syntax navigation selected by the worker.
    navigation: A,
    /// Lexical scopes and owners.
    scopes: S,
    /// Refine declared kinds.
    refinements: R,
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    X: ImplementationsServicePort,
    B: BindingsServicePort,
    P: ReferencesServicePort,
    A: NavigationServicePort,
    S: ScopesServicePort,
    R: RefinementsServicePort<Instruments = I>,
> DeclarationsService<I, V, E, C, X, B, P, A, S, R>
{
    /// Bind the worker's reader dependencies once.
    pub(super) fn new(
        instruments: I,
        view: V,
        elements: E,
        cells: C,
        DeclarationReaders {
            implementations,
            bindings,
            references,
            navigation,
        }: DeclarationReaders<X, B, P, A>,
        scopes: S,
        refinements: R,
    ) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            implementations,
            bindings,
            references,
            navigation,
            scopes,
            refinements,
        }
    }
    /// Distinguish methods with a receiver from associated and free functions.
    fn function_kind(&self, tree: &Tree<'_>, at: Position) -> Declared {
        if self.navigation.kind(tree, self.navigation.parent(tree, at))
            == Kind::Node(Node::AssocItemList)
        {
            let receives = matches!(
                self.navigation.child(tree, at, Kind::Node(Node::ParamList)),
                FoundPosition::Found(list)
                    if matches!(
                        self.navigation
                            .child(tree, list, Kind::Node(Node::SelfParam)),
                        FoundPosition::Found(_)
                    )
            );
            if receives {
                Declared::Method
            } else {
                Declared::AssociatedFunction
            }
        } else {
            Declared::Function
        }
    }
    /// Capture the name and span of a written declaration.
    fn written(&self, tree: &Tree<'_>, declared: Declared, named: Position) -> Option<Declaration> {
        Some(Declaration {
            declared,
            name: Option::from(self.navigation.name_text(tree, named))?,
            named,
            from: self.navigation.start(tree, named),
            to: self.navigation.end(tree, named),
        })
    }
    /// Intern the decimal spelling of a tuple field ordinal.
    fn number(&self, tree: &Tree<'_>, symbols: &mut Symbols, ordinal: ChildOrdinal) -> Symbol {
        let mut value = u32::from(ordinal);
        let mut digits = [0_u8; 20];
        let mut used = 0;
        // Written from the last slot back, one digit a slot, until the value is spent.
        for (slot, count) in digits.iter_mut().rev().zip(1..) {
            *slot = b'0' + (value % 10).to_le_bytes()[0];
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
        self.view
            .intern_derived(symbols, tree.source, NameText::from(text))
    }
    /// Find a type path through enclosing parentheses.
    fn path_of(&self, tree: &Tree<'_>, ty: Position) -> Option<Position> {
        if self.navigation.kind(tree, ty) == Kind::Node(Node::PathType) {
            Option::from(self.navigation.child(tree, ty, Kind::Node(Node::Path)))
        } else {
            None
        }
    }
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    X: ImplementationsServicePort,
    B: BindingsServicePort,
    P: ReferencesServicePort,
    A: NavigationServicePort,
    S: ScopesServicePort,
    R: RefinementsServicePort<Instruments = I>,
> DeclarationsServicePort for DeclarationsService<I, V, E, C, X, B, P, A, S, R>
{
    fn declaration_kind(&self, declared: Declared) -> DeclarationKind {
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
    fn named_kind(&self, node: Kind) -> NamedKind {
        NamedKind::from(
            NAMED
                .iter()
                .find(|(each, _)| *each == node)
                .map(|(_, declared)| *declared),
        )
    }
    fn imported(&self, tree: &Tree<'_>, node: Position) -> FoundDeclaration {
        if matches!(
            self.navigation
                .child(tree, node, Kind::Node(Node::UseTreeList)),
            FoundPosition::Found(_)
        ) || matches!(
            self.navigation.child(tree, node, Kind::Token(Token::Star)),
            FoundPosition::Found(_)
        ) {
            return FoundDeclaration::Absent;
        }
        if let FoundPosition::Found(rename) =
            self.navigation.child(tree, node, Kind::Node(Node::Rename))
        {
            return FoundDeclaration::from(
                Option::from(self.navigation.child(tree, rename, Kind::Node(Node::Name)))
                    .and_then(|name| self.written(tree, Declared::Use, name)),
            );
        }
        let FoundPosition::Found(path) = self.navigation.child(tree, node, Kind::Node(Node::Path))
        else {
            return FoundDeclaration::Absent;
        };
        let FoundPosition::Found(segment) =
            self.navigation
                .child(tree, path, Kind::Node(Node::PathSegment))
        else {
            return FoundDeclaration::Absent;
        };
        let FoundPosition::Found(mut name) =
            self.navigation
                .child(tree, segment, Kind::Node(Node::NameRef))
        else {
            return FoundDeclaration::Absent;
        };
        if ElementReads::children(&self.elements, tree.elements, name).any(|token| {
            (self.navigation.is_token(tree, token) == Leaf::Token)
                && self.navigation.kind(tree, token) == Kind::Token(Token::SelfKw)
        }) {
            let Some(outer) = self
                .navigation
                .ancestors(tree, node)
                .find(|each| self.navigation.kind(tree, *each) == Kind::Node(Node::UseTree))
            else {
                return FoundDeclaration::Absent;
            };
            let FoundPosition::Found(outer_path) =
                self.navigation.child(tree, outer, Kind::Node(Node::Path))
            else {
                return FoundDeclaration::Absent;
            };
            let FoundPosition::Found(outer_segment) =
                self.navigation
                    .child(tree, outer_path, Kind::Node(Node::PathSegment))
            else {
                return FoundDeclaration::Absent;
            };
            let FoundPosition::Found(outer_name) =
                self.navigation
                    .child(tree, outer_segment, Kind::Node(Node::NameRef))
            else {
                return FoundDeclaration::Absent;
            };
            name = outer_name;
        }
        FoundDeclaration::from(self.written(tree, Declared::Use, name))
    }
    fn declaration(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        at: Position,
    ) -> FoundDeclaration {
        let element = self.navigation.kind(tree, at);
        if element == Kind::Node(Node::LetStmt) {
            return FoundDeclaration::from(
                Option::from(self.bindings.bound_name(tree, at))
                    .and_then(|name| self.written(tree, Declared::Variable, name)),
            );
        }
        // A name bound by a destructuring `let`, unless it is written as a constant is: it may be one.
        if element == Kind::Node(Node::IdentPat) {
            if self.bindings.in_let_pattern(tree, at) == LetPattern::Outside {
                return FoundDeclaration::Absent;
            }
            let FoundPosition::Found(name) =
                self.navigation.child(tree, at, Kind::Node(Node::Name))
            else {
                return FoundDeclaration::Absent;
            };
            if self.bindings.looks_like_constant(tree, name) == Constness::Constant {
                return FoundDeclaration::Absent;
            }
            return FoundDeclaration::from(self.written(tree, Declared::Variable, name));
        }
        if element == Kind::Node(Node::Fn) {
            let declared = self.function_kind(tree, at);
            return FoundDeclaration::from(
                Option::from(self.navigation.child(tree, at, Kind::Node(Node::Name)))
                    .and_then(|name| self.written(tree, declared, name)),
            );
        }
        if element == Kind::Node(Node::TupleField) {
            let Some(index) = ElementReads::children(
                &self.elements,
                tree.elements,
                self.navigation.parent(tree, at),
            )
            .filter(|each| self.navigation.is_token(tree, *each) == Leaf::Node)
            .position(|each| each == at) else {
                return FoundDeclaration::Absent;
            };
            return FoundDeclaration::Declared(Declaration {
                declared: Declared::TupleField,
                name: self.number(
                    tree,
                    symbols,
                    ChildOrdinal::from(TableOrdinal::from_index(index).0),
                ),
                named: at,
                from: self.navigation.start(tree, at),
                to: self.navigation.end(tree, at),
            });
        }
        if element == Kind::Node(Node::Label) {
            return FoundDeclaration::from(
                Option::from(self.navigation.child(tree, at, Kind::Node(Node::Lifetime)))
                    .and_then(|name| self.written(tree, Declared::Label, name)),
            );
        }
        if element == Kind::Node(Node::LifetimeParam) {
            return FoundDeclaration::from(
                Option::from(self.navigation.child(tree, at, Kind::Node(Node::Lifetime)))
                    .and_then(|name| self.written(tree, Declared::LifetimeParameter, name)),
            );
        }
        if element == Kind::Node(Node::UseTree) {
            return self.imported(tree, at);
        }
        if element == Kind::Node(Node::Impl) {
            return match self.implementations.implemented(tree, symbols, at) {
                ImplHeader::Found(header) => FoundDeclaration::Declared(Declaration {
                    declared: Declared::Implementation,
                    name: header.name,
                    named: at,
                    from: header.from,
                    to: header.to,
                }),
                ImplHeader::Absent => FoundDeclaration::Absent,
            };
        }
        if element == Kind::Node(Node::ExternCrate) {
            let name = match self.navigation.child(tree, at, Kind::Node(Node::Rename)) {
                FoundPosition::Found(rename) => {
                    self.navigation.child(tree, rename, Kind::Node(Node::Name))
                }
                FoundPosition::Absent => self.navigation.child(tree, at, Kind::Node(Node::NameRef)),
            };
            return FoundDeclaration::from(
                Option::from(name).and_then(|name| self.written(tree, Declared::ExternCrate, name)),
            );
        }
        FoundDeclaration::from(Option::from(self.named_kind(element)).and_then(|declared| {
            let name = Option::from(self.navigation.child(tree, at, Kind::Node(Node::Name)))?;
            self.written(tree, declared, name)
        }))
    }
    fn identity(&self, declaration: &Declaration, at: Position) -> Position {
        if declaration.declared == Declared::Variable {
            declaration.named
        } else {
            at
        }
    }
    fn declaration_span(&self, declaration: &Declaration) -> ByteSpan {
        ByteSpan {
            start: declaration.from,
            end: declaration.to,
        }
    }
    fn supertrait_bounds<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        Option::from(
            self.navigation
                .child(tree, at, Kind::Node(Node::TypeBoundList)),
        )
        .into_iter()
        .flat_map(move |bounds| {
            ElementReads::children(&self.elements, tree.elements, bounds).filter(move |each| {
                self.navigation.kind(tree, *each) == Kind::Node(Node::TypeBound)
            })
        })
    }
    fn implementation(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        at: Position,
    ) -> ImplementationMatch {
        let FoundPosition::Found(written_for) =
            self.navigation.child(tree, at, Kind::Token(Token::ForKw))
        else {
            return ImplementationMatch::Absent;
        };
        let Some(before) = ElementReads::children(&self.elements, tree.elements, at)
            .take_while(|each| *each != written_for)
            .find(|each| self.navigation.is_type(tree, *each) == Typeness::Type)
        else {
            return ImplementationMatch::Absent;
        };
        let Some(after) = ElementReads::children(&self.elements, tree.elements, at)
            .skip_while(|each| *each != written_for)
            .find(|each| self.navigation.is_type(tree, *each) == Typeness::Type)
        else {
            return ImplementationMatch::Absent;
        };
        let Some(before_path) = self.path_of(tree, before) else {
            return ImplementationMatch::Absent;
        };
        let Some(target) = Option::from(self.references.name(tree, symbols, before_path)) else {
            return ImplementationMatch::Absent;
        };
        let only = self
            .path_of(tree, after)
            .and_then(|path| {
                let mut parts = self.references.segments(tree, path);
                let first = parts.next()?;
                parts.next().is_none().then_some(first)
            })
            .unwrap_or(Symbol::NO_SYMBOL);
        ImplementationMatch::TraitImpl(Implementation {
            contract: before,
            target,
            declaration: Option::from(self.implementations.declared_once(tree, symbols, only))
                .unwrap_or(at),
        })
    }
    fn defines_rows(
        &self,
        file: &mut FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = Result<DefinesRow, IncompleteDeclaration>> {
        let span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(DeclarationWriter.defines_rows)
        )));
        let tree = &file.tree;
        let symbols = &mut *file.symbols;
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
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter_map(move |at| {
                let _span = &span;
                if !wanted.contains(&self.elements.kind_at(tree.elements, at)) {
                    return None;
                }
                match self.declaration(tree, symbols, at) {
                    FoundDeclaration::Declared(declared) => {
                        let refinement = self.navigation.interned(
                            tree,
                            symbols,
                            self.refinements.refinement_name(declared.declared),
                        );
                        let owner = self.scopes.owner(tree, at);
                        Some(Ok(DefinesRow {
                            id: self.cells.node_id(tree.file, self.identity(&declared, at)),
                            kind: self.declaration_kind(declared.declared),
                            refinement: self.view.cell(refinement, symbols, tree.source, words),
                            name: self.view.cell(declared.name, symbols, tree.source, words),
                            owner,
                            file: tree.file,
                            span: self.declaration_span(&declared),
                        }))
                    }
                    FoundDeclaration::Absent => (self.bindings.names_a_possible_constant(tree, at)
                        == PossibleConstant::Possible)
                        .then(|| {
                            Err(IncompleteDeclaration {
                                reason: ReportText::from(NAME_LIKE_CONSTANT),
                                missing: Missing::Kind(
                                    <&str>::from(DeclarationKind::Variable).into(),
                                ),
                            })
                        }),
                }
            })
    }
    fn inherits_rows<'a>(
        &'a self,
        file: &'a mut FileParts<'_>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = InheritsRow> + 'a {
        let span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(DeclarationWriter.inherits_rows)
        )));
        let tree = &file.tree;
        let symbols = &mut *file.symbols;
        let wanted = [
            syntax_types::kind_bits(Kind::Node(Node::Trait)),
            syntax_types::kind_bits(Kind::Node(Node::Impl)),
        ];
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter_map(move |at| {
                let _span = &span;
                if !wanted.contains(&self.elements.kind_at(tree.elements, at)) {
                    return None;
                }
                let is_trait = self.navigation.kind(tree, at) == Kind::Node(Node::Trait);
                if is_trait
                    && self.navigation.has_child(tree, at, Kind::Node(Node::Name)) != Offspring::Has
                {
                    return None;
                }
                Some((at, is_trait))
            })
            .flat_map(move |(at, is_trait)| {
                let bounds = is_trait
                    .then(|| self.supertrait_bounds(tree, at))
                    .into_iter()
                    .flatten()
                    .map(move |bound| (at, Some(bound)));
                bounds.chain((!is_trait).then_some((at, None)))
            })
            .filter_map(move |(at, bound)| {
                let edge = if let Some(bound) = bound {
                    let contract = Option::from(self.navigation.first_node(tree, bound))?;
                    let target = Option::from(self.references.name(
                        tree,
                        symbols,
                        self.path_of(tree, contract)?,
                    ))?;
                    Implementation {
                        contract,
                        target,
                        declaration: at,
                    }
                } else {
                    Option::from(self.implementation(tree, symbols, at))?
                };
                Some(InheritsRow {
                    occurrence: self.cells.node_id(tree.file, edge.contract),
                    declaration: self.cells.node_id(tree.file, edge.declaration),
                    target: self.view.cell(edge.target, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: self.navigation.start(tree, edge.contract),
                        end: self.navigation.end(tree, edge.contract),
                    },
                })
            })
    }
}
