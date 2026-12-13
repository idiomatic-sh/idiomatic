//! Classify a node or token by its position under its parent.

use super::interface::FieldClassification;
use super::types::Holding;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::roles::{interface::Roles, types::AstField};
use crate::domain::siblings::interface::Siblings;
use crate::domain::siblings::types::{DeclarationPart, Match, Standing, WantedSibling};
use crate::domain::syntax::service::{is_root, is_token, kind, parent};
use crate::domain::syntax::types::{Kind, Leaf, Rootness};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSlice, Count, FileId, FileTreeWriter, Position};

/// Assigns grammar roles across each written file.
#[derive(Debug)]
pub(crate) struct FieldClassificationService<I, S, R> {
    /// Instruments selected by the provider.
    instruments: I,
    /// Sibling order and token selection.
    siblings: S,
    /// Field code vocabulary.
    roles: R,
}

/// Which of two roles an element plays: `then` when `holding` holds of it, `other` else.
const fn either(holding: Holding, then: AstField, other: AstField) -> AstField {
    match holding {
        Holding::Holds => then,
        Holding::Fails => other,
    }
}

/// Whether `count` is none.
fn none(count: Count) -> Holding {
    if usize::from(count) == 0 {
        Holding::Holds
    } else {
        Holding::Fails
    }
}

/// Whether the element at `at` is a node of kind `wanted`.
fn is(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
    wanted: Node,
) -> Holding {
    if kind(tree, at) == Kind::Node(wanted) {
        Holding::Holds
    } else {
        Holding::Fails
    }
}

impl<I: ryo_language::Instruments, S: Siblings, R: Roles> FieldClassificationService<I, S, R> {
    /// Compose the field classifier once per provider.
    pub(crate) const fn new(instruments: I, siblings: S, roles: R) -> Self {
        Self {
            instruments,
            siblings,
            roles,
        }
    }

    /// Whether no node comes before `at` among its siblings.
    fn leading(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Holding {
        none(self.siblings.before(tree, at, WantedSibling::Node))
    }

    /// Whether no token `wanted` comes before `at` among its siblings.
    fn ahead_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
        wanted: Token,
    ) -> Holding {
        none(self.siblings.before(tree, at, WantedSibling::Token(wanted)))
    }

    /// The role of the token `spelled` at `at` under a node of kind `holder`.
    fn token_role(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
        holder: Node,
        spelled: Token,
    ) -> AstField {
        let assigns = self
            .siblings
            .matching(WantedSibling::Assigning, Kind::Token(spelled))
            == Match::Wanted;
        match (holder, spelled) {
            (Node::Ident, _) => AstField::Name,
            (Node::BasicLit, _) => AstField::Value,
            (Node::BinaryExpr | Node::UnaryExpr, _) => AstField::Op,
            (Node::AssignStmt, _) if assigns => AstField::Tok,
            (
                Node::BranchStmt,
                Token::Break | Token::Continue | Token::Goto | Token::Fallthrough,
            )
            | (Node::GenDecl, Token::Import | Token::Const | Token::Type | Token::Var)
            | (Node::IncDecStmt, Token::Inc | Token::Dec)
            | (Node::RangeStmt, Token::Define | Token::Assign) => AstField::Tok,
            (Node::BlockStmt | Node::CompositeLit, Token::Lbrace) => AstField::Lbrace,
            (Node::BlockStmt | Node::CompositeLit, Token::Rbrace) => AstField::Rbrace,
            (
                Node::CallExpr | Node::GenDecl | Node::ParenExpr | Node::TypeAssertExpr,
                Token::Lparen,
            ) => AstField::Lparen,
            (
                Node::CallExpr | Node::GenDecl | Node::ParenExpr | Node::TypeAssertExpr,
                Token::Rparen,
            ) => AstField::Rparen,
            (
                Node::ArrayType | Node::IndexExpr | Node::IndexListExpr | Node::SliceExpr,
                Token::Lbrack,
            ) => AstField::Lbrack,
            (Node::IndexExpr | Node::IndexListExpr | Node::SliceExpr, Token::Rbrack) => {
                AstField::Rbrack
            }
            (Node::CallExpr | Node::Ellipsis, Token::Ellipsis) => AstField::Ellipsis,
            (Node::CaseClause | Node::CommClause, Token::Case | Token::Default) => AstField::Case,
            (
                Node::CaseClause | Node::CommClause | Node::KeyValueExpr | Node::LabeledStmt,
                Token::Colon,
            ) => AstField::Colon,
            (Node::ChanType, Token::Chan | Token::Arrow)
                if self.siblings.first(tree, at) == Standing::Edge =>
            {
                AstField::Begin
            }
            (Node::ChanType | Node::SendStmt, Token::Arrow) => AstField::Arrow,
            (Node::FieldList, Token::Lparen | Token::Lbrace | Token::Lbrack)
                if self.siblings.first(tree, at) == Standing::Edge =>
            {
                AstField::Opening
            }
            (Node::FieldList, Token::Rparen | Token::Rbrace | Token::Rbrack)
                if self.siblings.last(tree, at) == Standing::Edge =>
            {
                AstField::Closing
            }
            (Node::DeferStmt, Token::Defer) => AstField::Defer,
            (Node::GoStmt, Token::Go) => AstField::Go,
            (Node::File, Token::Package) => AstField::Package,
            (Node::ForStmt | Node::RangeStmt, Token::For) => AstField::For,
            (Node::RangeStmt, Token::Range) => AstField::Range,
            (Node::FuncType, Token::Func) => AstField::Func,
            (Node::IfStmt, Token::If) => AstField::If,
            (Node::InterfaceType, Token::Interface) => AstField::Interface,
            (Node::StructType, Token::Struct) => AstField::Struct,
            (Node::MapType, Token::Map) => AstField::Map,
            (Node::ReturnStmt, Token::Return) => AstField::Return,
            (Node::SelectStmt, Token::Select) => AstField::Select,
            (Node::SwitchStmt | Node::TypeSwitchStmt, Token::Switch) => AstField::Switch,
            (Node::StarExpr, Token::Mul) => AstField::Star,
            (Node::TypeSpec, Token::Assign) => AstField::Assign,
            (Node::EmptyStmt, Token::Semicolon) => AstField::Semicolon,
            _ => AstField::None,
        }
    }

    /// The role of a node of a function type.
    fn signature_role(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> AstField {
        let named = usize::from(
            self.siblings
                .among(tree, at, WantedSibling::NodeOf(Node::Ident)),
        ) > 0;
        if is(tree, at, Node::Ident) == Holding::Holds {
            return AstField::Name;
        }
        if named
            && usize::from(
                self.siblings
                    .before(tree, at, WantedSibling::NodeOf(Node::Ident)),
            ) == 0
        {
            return AstField::Recv;
        }
        if self.siblings.opening(tree, at) == Some(Token::Lbrack) {
            return AstField::TypeParams;
        }
        let unbracketed = |each: &Position| {
            kind(tree, *each) == Kind::Node(Node::FieldList)
                && self.siblings.opening(tree, *each) != Some(Token::Lbrack)
        };
        let lists = self
            .siblings
            .siblings(tree, at)
            .take_while(|each| *each != at)
            .filter(unbracketed)
            .count();
        let receivers = self
            .siblings
            .siblings(tree, at)
            .take_while(|each| named && kind(tree, *each) != Kind::Node(Node::Ident))
            .filter(unbracketed)
            .count();
        if lists <= receivers {
            AstField::Params
        } else {
            AstField::Results
        }
    }

    /// The role of a node of a field: its names, then its type, then a tag.
    fn field_role(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> AstField {
        let tagged = self
            .siblings
            .siblings(tree, at)
            .filter(|each| is_token(tree, *each) == Leaf::Node)
            .last()
            .is_some_and(|each| kind(tree, each) == Kind::Node(Node::BasicLit))
            && usize::from(self.siblings.among(tree, at, WantedSibling::Node)) > 1;
        match (usize::from(self.siblings.nodes_after(tree, at)), tagged) {
            (0, true) => AstField::Tag,
            (0, false) | (1, true) => AstField::Type,
            (_, _) => AstField::Names,
        }
    }

    /// The role of a part of the header of an `if` or a switch.
    fn header_role(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
        then: AstField,
    ) -> AstField {
        let parted = usize::from(self.siblings.among(
            tree,
            at,
            WantedSibling::Token(Token::Semicolon),
        )) > 0;
        if parted && self.ahead_of(tree, at, Token::Semicolon) == Holding::Holds {
            AstField::Init
        } else {
            then
        }
    }

    /// The role of a node of a `for`.
    fn loop_role(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> AstField {
        if none(self.siblings.nodes_after(tree, at)) == Holding::Holds {
            return AstField::Body;
        }
        if usize::from(
            self.siblings
                .among(tree, at, WantedSibling::Token(Token::Semicolon)),
        ) == 0
        {
            return AstField::Cond;
        }
        match usize::from(
            self.siblings
                .before(tree, at, WantedSibling::Token(Token::Semicolon)),
        ) {
            0 => AstField::Init,
            1 => AstField::Cond,
            _ => AstField::Post,
        }
    }

    /// The role of a node of an `if`.
    fn if_role(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> AstField {
        if self.ahead_of(tree, at, Token::Else) == Holding::Fails {
            return AstField::Else;
        }
        let body = self
            .siblings
            .siblings(tree, at)
            .skip_while(|each| *each != at)
            .skip(1)
            .find(|each| {
                is_token(tree, *each) == Leaf::Node || kind(tree, *each) == Kind::Token(Token::Else)
            })
            .is_none_or(|each| kind(tree, each) == Kind::Token(Token::Else));
        if body {
            AstField::Body
        } else {
            self.header_role(tree, at, AstField::Cond)
        }
    }

    /// The role of a node of a slice expression.
    fn slice_role(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> AstField {
        if self.leading(tree, at) == Holding::Holds {
            return AstField::FieldX;
        }
        match usize::from(
            self.siblings
                .before(tree, at, WantedSibling::Token(Token::Colon)),
        ) {
            0 => AstField::Low,
            1 => AstField::High,
            _ => AstField::Max,
        }
    }

    /// The role of a node of a `range` statement.
    fn range_role(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> AstField {
        if self.ahead_of(tree, at, Token::Range) == Holding::Holds {
            either(self.leading(tree, at), AstField::Key, AstField::Value)
        } else {
            either(
                none(self.siblings.nodes_after(tree, at)),
                AstField::Body,
                AstField::FieldX,
            )
        }
    }

    /// The role of a node of a switch or a type switch.
    fn switch_role(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
        then: AstField,
    ) -> AstField {
        either(
            none(self.siblings.nodes_after(tree, at)),
            AstField::Body,
            self.header_role(tree, at, then),
        )
    }

    /// The role of a node of a type spec.
    fn type_spec_role(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> AstField {
        match (self.leading(tree, at), is(tree, at, Node::FieldList)) {
            (Holding::Holds, _) => AstField::Name,
            (Holding::Fails, Holding::Holds) => AstField::TypeParams,
            (Holding::Fails, Holding::Fails) => AstField::Type,
        }
    }
}

impl<I: ryo_language::Instruments, S: Siblings, R: Roles> FieldClassification
    for FieldClassificationService<I, S, R>
{
    fn node_role(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
        holder: Node,
    ) -> AstField {
        match holder {
            Node::ArrayType | Node::Ellipsis => either(
                none(self.siblings.nodes_after(tree, at)),
                AstField::Elt,
                AstField::Len,
            ),
            Node::BinaryExpr => either(self.leading(tree, at), AstField::FieldX, AstField::FieldY),
            Node::CallExpr => either(self.leading(tree, at), AstField::Fun, AstField::Args),
            Node::ChanType => AstField::Value,
            Node::CompositeLit => either(
                self.ahead_of(tree, at, Token::Lbrace),
                AstField::Type,
                AstField::Elts,
            ),
            Node::IndexExpr => either(self.leading(tree, at), AstField::FieldX, AstField::Index),
            Node::IndexListExpr => {
                either(self.leading(tree, at), AstField::FieldX, AstField::Indices)
            }
            Node::SelectorExpr => either(self.leading(tree, at), AstField::FieldX, AstField::Sel),
            Node::SliceExpr => self.slice_role(tree, at),
            Node::InterfaceType => AstField::Methods,
            Node::StructType => AstField::Fields,
            Node::KeyValueExpr => either(
                self.ahead_of(tree, at, Token::Colon),
                AstField::Key,
                AstField::Value,
            ),
            Node::MapType => either(self.leading(tree, at), AstField::Key, AstField::Value),
            Node::TypeAssertExpr => either(
                self.ahead_of(tree, at, Token::Lparen),
                AstField::FieldX,
                AstField::Type,
            ),
            Node::FuncType => self.signature_role(tree, at),
            Node::FuncDecl | Node::FuncLit => {
                either(is(tree, at, Node::FuncType), AstField::Type, AstField::Body)
            }
            Node::ExprStmt
            | Node::IncDecStmt
            | Node::ParenExpr
            | Node::StarExpr
            | Node::UnaryExpr => AstField::FieldX,
            Node::AssignStmt => either(
                none(self.siblings.before(tree, at, WantedSibling::Assigning)),
                AstField::Lhs,
                AstField::Rhs,
            ),
            Node::BlockStmt | Node::FieldList => AstField::List,
            Node::BranchStmt => AstField::Label,
            Node::LabeledStmt => either(self.leading(tree, at), AstField::Label, AstField::Stmt),
            Node::CaseClause => either(
                self.ahead_of(tree, at, Token::Colon),
                AstField::List,
                AstField::Body,
            ),
            Node::CommClause => either(
                self.ahead_of(tree, at, Token::Colon),
                AstField::Comm,
                AstField::Body,
            ),
            Node::SelectStmt => AstField::Body,
            Node::DeclStmt => AstField::Decl,
            Node::DeferStmt | Node::GoStmt => AstField::Call,
            Node::ForStmt => self.loop_role(tree, at),
            Node::IfStmt => self.if_role(tree, at),
            Node::SwitchStmt => self.switch_role(tree, at, AstField::Tag),
            Node::TypeSwitchStmt => self.switch_role(tree, at, AstField::Assign),
            Node::RangeStmt => self.range_role(tree, at),
            Node::ReturnStmt => AstField::Results,
            Node::SendStmt => either(self.leading(tree, at), AstField::Chan, AstField::Value),
            Node::Field => self.field_role(tree, at),
            Node::File => either(is(tree, at, Node::Ident), AstField::Name, AstField::Decls),
            Node::ImportSpec => either(is(tree, at, Node::Ident), AstField::Name, AstField::Path),
            Node::GenDecl => AstField::Specs,
            Node::TypeSpec => self.type_spec_role(tree, at),
            Node::ValueSpec if self.ahead_of(tree, at, Token::Assign) == Holding::Fails => {
                AstField::Values
            }
            Node::ValueSpec => match self.siblings.name_or_type(tree, at) {
                DeclarationPart::Name => AstField::Names,
                DeclarationPart::Type => AstField::Type,
            },
            Node::BadDecl
            | Node::BadExpr
            | Node::BadStmt
            | Node::BasicLit
            | Node::Comment
            | Node::CommentGroup
            | Node::EmptyStmt
            | Node::Ident
            | Node::Package => AstField::None,
        }
    }

    fn field_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> AstField {
        if is_root(tree, at) == Rootness::Root {
            return AstField::None;
        }
        let Kind::Node(holder) = kind(tree, parent(tree, at)) else {
            return AstField::None;
        };
        match kind(tree, at) {
            Kind::Token(Token::Comment) | Kind::Extra(_) => AstField::None,
            Kind::Token(spelled) => self.token_role(tree, at, holder, spelled),
            Kind::Node(_) => self.node_role(tree, at, holder),
        }
    }

    fn classify(
        &self,
        tree: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
        source: ByteSlice<'_>,
        file: FileId,
        fields: ryo_language::FieldRequest,
    ) {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::GoPoint::WalkTree,
        ));
        // Each role depends on both earlier and later siblings. Only visit a complete tree.
        let classified = if fields == ryo_language::FieldRequest::Wanted {
            self.instruments.measure(
                ryo_language::PointName::from(
                    crate::domain::language::constants::POINT_FIELD_CLASSIFICATION,
                ),
                || {
                    self.roles.write_fields(tree, |table, at| {
                        self.field_of(
                            &WalkedTree {
                                table,
                                source,
                                file,
                            },
                            at,
                        )
                    })
                },
            )
        } else {
            Count::from(0_usize)
        };
        self.instruments.leave(
            start,
            &[ryo_language::MeasurementCount {
                name: ryo_language::CountName::from(
                    crate::domain::language::constants::COUNT_ELEMENTS,
                ),
                value: u64::try_from(usize::from(classified))
                    .unwrap_or(u64::MAX)
                    .into(),
            }],
        );
    }
}
