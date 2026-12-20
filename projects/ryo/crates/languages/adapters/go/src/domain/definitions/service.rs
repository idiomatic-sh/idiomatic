//! Implementation of `DefinitionsServicePort`.

use super::constants::{
    ALIAS, CONSTANT, DEFINED_TYPE, EMBEDDED_FIELD, FIELD, FUNCTION, IMPORT, INTERFACE,
    INTERFACE_METHOD, LABEL, METHOD, RANGE_VARIABLE, SHORT_VARIABLE, STRUCT, TYPE_PARAMETER,
    TYPE_SWITCH_VARIABLE, VARIABLE,
};
use super::interface::DefinitionsServicePort;
use super::types::{
    Annotation, Assignment, Declaration, DeclarationShape, DeclaredName, Defined, FoundDeclaration,
    Meaning, NameSpelling,
};
use crate::domain::assignments::interface::AssignmentsServicePort;
use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::go_names::types::Blankness;
use crate::domain::nodes::types::Node;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::signature_lookup::constants::{PARAMETER, RECEIVER, RESULT, VARIADIC};
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use crate::domain::signature_lookup::types::{Listing, SignatureRefinement};
use crate::domain::spec_lookup::interface::SpecLookupServicePort;
use crate::domain::spec_lookup::types::{Declares, Underlying};
use crate::domain::string_token::interface::StringTokenServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Ancestors;
use crate::domain::syntax::types::ChildNodes;
use crate::domain::syntax::types::ChildTokens;
use crate::domain::syntax::types::Text;
use crate::domain::syntax::types::{Kind, SiblingOrder};
use crate::domain::tokens::types::Token;
use ryo_language::AnnotatesRow;
use ryo_language::AssignsRow;
use ryo_language::DeclarationKind;
use ryo_language::DefinesRow;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Symbol;
/// Worker-bound reader for definitions.
#[derive(Debug)]
pub(super) struct DefinitionsService<I, N, T, S, R, C, H, P> {
    /// Worker traversal shared with the other declaration readers.
    readers: DeclarationReaders<R, C, H, P>,
    /// Recorder selected at worker construction.
    instruments: I,
    /// Worker-selected names.
    names: N,
    /// Worker-selected tokens.
    tokens: T,
    /// Worker-selected statements.
    statements: S,
}
impl<
    I: Instruments,
    N,
    T,
    S,
    R: FieldsServicePort,
    C: ScopeLookupServicePort,
    H: SignatureLookupServicePort,
    P: SpecLookupServicePort,
> DefinitionsService<I, N, T, S, R, C, H, P>
{
    /// Bind this reader once for the worker.
    pub(super) const fn new(
        instruments: I,
        names: N,
        tokens: T,
        statements: S,
        readers: DeclarationReaders<R, C, H, P>,
    ) -> Self {
        Self {
            readers,
            instruments,
            names,
            tokens,
            statements,
        }
    }
    /// The type declaration, or the file, that holds the element at `at`.
    fn holder(&self, tree: &WalkedTree<'_>, at: Position) -> Position {
        Ancestors::from((tree.table, at))
            .find(|each| Kind::from((tree.table, *each)) == Kind::Node(Node::TypeSpec))
            .unwrap_or_else(|| self.readers.scopes.enclosing(tree, at))
    }

    /// What the fields of the list that holds the field at `field` declare.
    fn meaning(&self, tree: &WalkedTree<'_>, field: Position) -> Option<Meaning> {
        let list = Element::from((tree.table, field)).parent;
        let listed = Option::from(self.readers.signatures.listing(tree, list))?;
        let function = || match self.readers.signatures.callable(tree, list) {
            crate::domain::signature_lookup::types::OwningCallable::Present(each) => {
                Some(each.callable)
            }
            crate::domain::signature_lookup::types::OwningCallable::Absent => None,
        };
        let variadic = || {
            Option::from(self.readers.fields.field_type(tree, field))
                .is_some_and(|each| Kind::from((tree.table, each)) == Kind::Node(Node::Ellipsis))
        };
        let (kind, word, owner) = match listed {
            Listing::Members => (DeclarationKind::Property, FIELD, self.holder(tree, field)),
            Listing::Methods => (
                DeclarationKind::Method,
                INTERFACE_METHOD,
                self.holder(tree, field),
            ),
            Listing::Receiver => (DeclarationKind::Parameter, RECEIVER, function()?),
            Listing::Parameters => (
                DeclarationKind::Parameter,
                if variadic() { VARIADIC } else { PARAMETER },
                function()?,
            ),
            Listing::Results => (DeclarationKind::Parameter, RESULT, function()?),
            Listing::TypeParameters => {
                let owner = Element::from((tree.table, list)).parent;
                let owner = if Kind::from((tree.table, owner)) == Kind::Node(Node::FuncType) {
                    Element::from((tree.table, owner)).parent
                } else {
                    owner
                };
                (DeclarationKind::TypeParameter, TYPE_PARAMETER, owner)
            }
        };
        Some(Meaning { kind, word, owner })
    }
}

/// What a declaration is: its shared kind and Go's word for it.
const fn defined(kind: DeclarationKind, word: SignatureRefinement) -> Defined {
    Defined { kind, word }
}

impl<
    I: Instruments,
    N: GoNamesServicePort,
    T: StringTokenServicePort,
    S: AssignmentsServicePort,
    R: FieldsServicePort,
    C: ScopeLookupServicePort,
    H: SignatureLookupServicePort,
    P: SpecLookupServicePort,
> DefinitionsServicePort for DefinitionsService<I, N, T, S, R, C, H, P>
{
    fn defines_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = DefinesRow> + 'a {
        let rows = [
            Kind::Node(Node::FuncDecl),
            Kind::Node(Node::TypeSpec),
            Kind::Node(Node::ValueSpec),
            Kind::Node(Node::ImportSpec),
            Kind::Node(Node::Field),
            Kind::Node(Node::AssignStmt),
            Kind::Node(Node::RangeStmt),
            Kind::Node(Node::LabeledStmt),
        ]
        .into_iter()
        .flat_map(move |wanted| tree.table[syntax_types::kind_bits(wanted)].iter().copied())
        .flat_map(move |at| {
            self.declarations(tree, at).filter_map(move |declared| {
                let name = Option::from(self.declared_name(tree, words, &declared))?;
                Some(DefinesRow {
                    id: self.names.node(tree, at),
                    kind: declared.defined.kind,
                    refinement: self.word(words, declared.defined.word),
                    name,
                    owner: self.names.node(tree, declared.owner),
                    file: tree.file,
                    span: Element::from((tree.table, declared.named)).span,
                })
            })
        });
        // One lazy span covers the projection and closes on exhaustion or drop.
        let observer = &self.instruments;
        std::iter::once_with(move || {
            let scope = observer.span(PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DefinitionsService.defines_rows)
            )));
            rows.inspect(move |_| {
                let _active = &scope;
            })
        })
        .flatten()
    }

    fn assigns_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
    ) -> impl Iterator<Item = AssignsRow> + 'a {
        let initializers = tree.table[syntax_types::kind_bits(Kind::Node(Node::ValueSpec))]
            .iter()
            .copied()
            .flat_map(move |at| {
                self.initializers(tree, at).map(move |assigned| AssignsRow {
                    occurrence: self.names.node(tree, at),
                    binding: self.names.node(tree, assigned.binding),
                    value: self.names.node(tree, assigned.value),
                    owner: self.readers.scopes.owner(tree, at),
                    file: tree.file,
                    span: Element::from((tree.table, assigned.value)).span,
                })
            });
        let rows = self.statements.statement_rows(tree).chain(initializers);
        // One lazy span covers the projection and closes on exhaustion or drop.
        let observer = &self.instruments;
        std::iter::once_with(move || {
            let scope = observer.span(PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DefinitionsService.assigns_rows)
            )));
            rows.inspect(move |_| {
                let _active = &scope;
            })
        })
        .flatten()
    }

    fn annotates_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = AnnotatesRow> + 'a {
        let rows = [Kind::Node(Node::Field), Kind::Node(Node::ValueSpec)]
            .into_iter()
            .flat_map(move |wanted| tree.table[syntax_types::kind_bits(wanted)].iter().copied())
            .flat_map(move |at| {
                self.annotations(tree, at)
                    .map(move |annotated| AnnotatesRow {
                        occurrence: self.names.node(tree, annotated.annotation),
                        owner: self.names.node(tree, annotated.target),
                        annotation: self.names.named(
                            words,
                            NameText::from(
                                Text::from((tree.table, tree.source, annotated.annotation)).0,
                            ),
                        ),
                        file: tree.file,
                        span: Element::from((tree.table, annotated.annotation)).span,
                    })
            });
        // One lazy span covers the projection and closes on exhaustion or drop.
        let observer = &self.instruments;
        std::iter::once_with(move || {
            let scope = observer.span(PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DefinitionsService.annotates_rows)
            )));
            rows.inspect(move |_| {
                let _active = &scope;
            })
        })
        .flatten()
    }

    fn word(&self, symbols: &WalkWords<'_>, text: SignatureRefinement) -> Symbol {
        self.names.named(symbols, NameText::from(text.0))
    }

    fn shape(&self, tree: &WalkedTree<'_>, at: Position) -> DeclarationShape {
        match Kind::from((tree.table, at)) {
            Kind::Node(Node::FuncDecl) => DeclarationShape::Function,
            Kind::Node(Node::TypeSpec) => DeclarationShape::Type,
            Kind::Node(Node::ValueSpec) => DeclarationShape::Values,
            Kind::Node(Node::ImportSpec) => DeclarationShape::Import,
            Kind::Node(Node::Field) => DeclarationShape::Field,
            Kind::Node(Node::AssignStmt | Node::RangeStmt) => DeclarationShape::Variables,
            Kind::Node(Node::LabeledStmt) => DeclarationShape::Label,
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => DeclarationShape::Nothing,
        }
    }

    fn function_declaration(&self, tree: &WalkedTree<'_>, at: Position) -> FoundDeclaration {
        let parts = self.readers.signatures.signature(tree, at);
        let Some(name) = parts
            .name
            .filter(|each| self.names.blankness(tree, *each) == Blankness::Named)
        else {
            return FoundDeclaration::Absent;
        };
        let (kind, word) = if parts.receiver.is_some() {
            (DeclarationKind::Method, METHOD)
        } else {
            (DeclarationKind::Function, FUNCTION)
        };
        FoundDeclaration::Present(Declaration {
            defined: defined(kind, word),
            written: NameSpelling::Identifier,
            owner: self.readers.scopes.enclosing(tree, at),
            named: name,
        })
    }

    fn label_declaration(&self, tree: &WalkedTree<'_>, at: Position) -> FoundDeclaration {
        let Some(name) = ChildNodes::from((tree.table, at))
            .next()
            .filter(|each| Kind::from((tree.table, *each)) == Kind::Node(Node::Ident))
            .filter(|each| self.names.blankness(tree, *each) == Blankness::Named)
        else {
            return FoundDeclaration::Absent;
        };
        FoundDeclaration::Present(Declaration {
            defined: defined(DeclarationKind::Label, LABEL),
            written: NameSpelling::Identifier,
            owner: self.readers.scopes.enclosing(tree, at),
            named: name,
        })
    }

    fn type_declaration(&self, tree: &WalkedTree<'_>, at: Position) -> FoundDeclaration {
        let Some(name) = Option::from(self.readers.specs.name(tree, at))
            .filter(|each| self.names.blankness(tree, *each) == Blankness::Named)
        else {
            return FoundDeclaration::Absent;
        };
        let (kind, word) = match self.readers.specs.underlying(tree, at) {
            Underlying::Structure => (DeclarationKind::Struct, STRUCT),
            Underlying::Interface => (DeclarationKind::Interface, INTERFACE),
            Underlying::Alias => (DeclarationKind::TypeAlias, ALIAS),
            Underlying::Other => (DeclarationKind::Type, DEFINED_TYPE),
        };
        FoundDeclaration::Present(Declaration {
            defined: defined(kind, word),
            written: NameSpelling::Identifier,
            owner: self.readers.scopes.enclosing(tree, at),
            named: name,
        })
    }

    fn value_declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a {
        let (kind, word) = match Option::from(self.readers.specs.declares(tree, at)) {
            Some(Declares::Constants) => (DeclarationKind::Constant, CONSTANT),
            Some(Declares::Variables | Declares::Types | Declares::Imports) | None => {
                (DeclarationKind::Variable, VARIABLE)
            }
        };
        let owner = self.readers.scopes.enclosing(tree, at);
        self.readers
            .specs
            .names(tree, at)
            .filter(|each| self.names.blankness(tree, *each) == Blankness::Named)
            .map(move |named| Declaration {
                defined: defined(kind, word),
                written: NameSpelling::Identifier,
                owner,
                named,
            })
    }

    fn import_declaration(&self, tree: &WalkedTree<'_>, at: Position) -> FoundDeclaration {
        if Option::from(self.readers.specs.import_name(tree, at))
            .is_some_and(|each| self.names.blankness(tree, each) == Blankness::Blank)
        {
            return FoundDeclaration::Absent;
        }
        FoundDeclaration::Present(Declaration {
            defined: defined(DeclarationKind::Import, IMPORT),
            written: NameSpelling::Import,
            owner: self.readers.scopes.enclosing(tree, at),
            named: Option::from(self.readers.specs.import_name(tree, at))
                .or_else(|| Option::from(self.readers.specs.import_path(tree, at)))
                .unwrap_or(at),
        })
    }

    fn field_declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a {
        let meant = self.meaning(tree, at);
        let identified = meant.into_iter().flat_map(move |meant| {
            self.readers
                .fields
                .field_names(tree, at)
                .filter(|each| self.names.blankness(tree, *each) == Blankness::Named)
                .map(move |named| Declaration {
                    defined: defined(meant.kind, meant.word),
                    written: NameSpelling::Identifier,
                    owner: meant.owner,
                    named,
                })
        });
        let embedded = meant
            .filter(|meant| meant.kind == DeclarationKind::Property)
            .filter(|_| self.readers.fields.field_names(tree, at).next().is_none())
            .and_then(|meant| {
                Option::from(self.readers.fields.field_type(tree, at)).map(|named| Declaration {
                    defined: defined(DeclarationKind::Property, EMBEDDED_FIELD),
                    written: NameSpelling::Embedded,
                    owner: meant.owner,
                    named,
                })
            });
        identified.chain(embedded)
    }

    fn variable_declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a {
        let declares = matches!(
            self.statements.operator(tree, at),
            crate::domain::assignments::types::AssignmentOperator::Present(each)
                if each.token == Token::Define
        );
        let word = if Kind::from((tree.table, at)) == Kind::Node(Node::RangeStmt) {
            RANGE_VARIABLE
        } else if Kind::from((tree.table, Element::from((tree.table, at)).parent))
            == Kind::Node(Node::TypeSwitchStmt)
        {
            TYPE_SWITCH_VARIABLE
        } else {
            SHORT_VARIABLE
        };
        let owner = self.readers.scopes.enclosing(tree, at);
        self.statements
            .left(tree, at)
            .filter(move |each| {
                declares
                    && Kind::from((tree.table, *each)) == Kind::Node(Node::Ident)
                    && self.names.blankness(tree, *each) == Blankness::Named
            })
            .map(move |named| Declaration {
                defined: defined(DeclarationKind::Variable, word),
                written: NameSpelling::Identifier,
                owner,
                named,
            })
    }

    fn declared_name(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        declaration: &Declaration,
    ) -> DeclaredName {
        match declaration.written {
            NameSpelling::Identifier => {
                Option::from(self.names.name_of(tree, symbols, declaration.named)).into()
            }
            NameSpelling::Embedded => {
                Option::from(self.names.embedded_name(tree, symbols, declaration.named)).into()
            }
            NameSpelling::Import => DeclaredName::Present(self.names.import_binding(
                tree,
                symbols,
                Element::from((tree.table, declaration.named)).parent,
            )),
        }
    }

    fn annotations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Annotation> + 'a {
        let listed = (Kind::from((tree.table, at)) == Kind::Node(Node::Field))
            .then(|| {
                Option::from(
                    self.readers
                        .signatures
                        .listing(tree, Element::from((tree.table, at)).parent),
                )
            })
            .flatten();
        let field_type = matches!(
            listed,
            Some(Listing::Members | Listing::Receiver | Listing::Parameters | Listing::Results)
        )
        .then(|| Option::from(self.readers.fields.field_type(tree, at)))
        .flatten();
        let spec_type = (Kind::from((tree.table, at)) == Kind::Node(Node::ValueSpec))
            .then(|| Option::from(self.readers.specs.value_type(tree, at)))
            .flatten();
        let fields = field_type.into_iter().flat_map(move |annotation| {
            let mut named = self.readers.fields.field_names(tree, at).peekable();
            let unnamed = named.peek().is_none().then_some(Annotation {
                annotation,
                target: at,
            });
            named
                .map(move |target| Annotation { annotation, target })
                .chain(unnamed)
        });
        let specs = spec_type.into_iter().flat_map(move |annotation| {
            self.readers
                .specs
                .names(tree, at)
                .map(move |target| Annotation { annotation, target })
        });
        fields.chain(specs)
    }

    fn initializers<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Assignment> + 'a {
        let assign = ChildTokens::from((tree.table, at))
            .find(|each| each.token == Token::Assign)
            .map(|each| each.at);
        self.readers
            .specs
            .names(tree, at)
            .zip(ChildNodes::from((tree.table, at)).skip_while(move |each| {
                assign.is_none_or(|assign| {
                    SiblingOrder::from((tree.table, *each, assign)) == SiblingOrder::Before
                })
            }))
            .filter(move |(binding, value)| {
                Kind::from((tree.table, *binding)) == Kind::Node(Node::Ident)
                    && matches!(
                        self.tokens.string_token(tree, *value),
                        crate::domain::string_token::types::FoundStringToken::Present(_)
                    )
            })
            .map(|(binding, value)| Assignment { binding, value })
    }

    fn declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a {
        let shaped = self.shape(tree, at);
        let one = match shaped {
            DeclarationShape::Function => Option::from(self.function_declaration(tree, at)),
            DeclarationShape::Type => Option::from(self.type_declaration(tree, at)),
            DeclarationShape::Import => Option::from(self.import_declaration(tree, at)),
            DeclarationShape::Label => Option::from(self.label_declaration(tree, at)),
            DeclarationShape::Values
            | DeclarationShape::Field
            | DeclarationShape::Variables
            | DeclarationShape::Nothing => None,
        };
        let values =
            (shaped == DeclarationShape::Values).then(|| self.value_declarations(tree, at));
        let fields = (shaped == DeclarationShape::Field).then(|| self.field_declarations(tree, at));
        let variables =
            (shaped == DeclarationShape::Variables).then(|| self.variable_declarations(tree, at));
        one.into_iter()
            .chain(values.into_iter().flatten())
            .chain(fields.into_iter().flatten())
            .chain(variables.into_iter().flatten())
    }
}
