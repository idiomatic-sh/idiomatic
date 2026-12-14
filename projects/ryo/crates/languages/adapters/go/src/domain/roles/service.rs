//! Implementation of `RolesServicePort`: `go/ast` field roles and `Field` name/type helpers.

use super::interface::RolesServicePort;
use super::types::{AstField, Holding};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::siblings::interface::SiblingsServicePort;
use crate::domain::siblings::types::{DeclarationPart, Match, Standing, WantedSibling};
use crate::domain::syntax::service::{is_root, is_token, kind, nodes, parent};
use crate::domain::syntax::types::{Kind, Leaf, Rootness};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSlice, Count, FieldCode, FileId, FileTreeWriter, NameText, Position,
    field_code_from_le_bytes,
};
use strum::IntoEnumIterator as _;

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

/// Classify syntax using the sibling reader selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct RolesService<I, S> {
    /// Worker recorder.
    instruments: I,
    /// Relative position and declaration rules.
    siblings: S,
}

impl<I: ryo_language::Instruments, S: SiblingsServicePort> RolesService<I, S> {
    /// Bind once before processing files.
    pub(super) const fn new(instruments: I, siblings: S) -> Self {
        Self {
            instruments,
            siblings,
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

    /// Resolve a child node by its parent and significant siblings.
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

    /// Read the field of a node or token, leaving roots and trivia unassigned.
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

    /// Bind the field writer to the current file and count visited elements.
    fn fields_for<K>(
        &self,
        source: ByteSlice<'_>,
        file: FileId,
        classified: &std::cell::Cell<Count>,
    ) -> impl Fn(&ryo_language::FileTree<K>, Position) -> FieldCode
    where
        K: ryo_language::Instruments,
    {
        move |table, at| {
            classified.set(Count::from(usize::from(classified.get()).saturating_add(1)));
            self.field_bits(self.field_of(
                &WalkedTree {
                    table,
                    source,
                    file,
                },
                at,
            ))
        }
    }
}

impl<I: ryo_language::Instruments, S: SiblingsServicePort> RolesServicePort for RolesService<I, S> {
    fn field_bits(&self, field: AstField) -> FieldCode {
        let ordinal: u16 = match field {
            AstField::None => 0,
            AstField::Args => 1,
            AstField::Arrow => 2,
            AstField::Assign => 3,
            AstField::Begin => 4,
            AstField::Body => 5,
            AstField::Call => 6,
            AstField::Case => 7,
            AstField::Chan => 8,
            AstField::Closing => 9,
            AstField::Colon => 10,
            AstField::Comm => 11,
            AstField::Cond => 12,
            AstField::Decl => 13,
            AstField::Decls => 14,
            AstField::Defer => 15,
            AstField::Ellipsis => 16,
            AstField::Else => 17,
            AstField::Elt => 18,
            AstField::Elts => 19,
            AstField::Fields => 20,
            AstField::For => 21,
            AstField::Fun => 22,
            AstField::Func => 23,
            AstField::Go => 24,
            AstField::High => 25,
            AstField::If => 26,
            AstField::Index => 27,
            AstField::Indices => 28,
            AstField::Init => 29,
            AstField::Interface => 30,
            AstField::Key => 31,
            AstField::Label => 32,
            AstField::Lbrace => 33,
            AstField::Lbrack => 34,
            AstField::Len => 35,
            AstField::Lhs => 36,
            AstField::List => 37,
            AstField::Low => 38,
            AstField::Lparen => 39,
            AstField::Map => 40,
            AstField::Max => 41,
            AstField::Methods => 42,
            AstField::Name => 43,
            AstField::Names => 44,
            AstField::Op => 45,
            AstField::Opening => 46,
            AstField::Package => 47,
            AstField::Params => 48,
            AstField::Path => 49,
            AstField::Post => 50,
            AstField::Range => 51,
            AstField::Rbrace => 52,
            AstField::Rbrack => 53,
            AstField::Recv => 54,
            AstField::Results => 55,
            AstField::Return => 56,
            AstField::Rhs => 57,
            AstField::Rparen => 58,
            AstField::Select => 59,
            AstField::Sel => 60,
            AstField::Semicolon => 61,
            AstField::Specs => 62,
            AstField::Star => 63,
            AstField::Stmt => 64,
            AstField::Struct => 65,
            AstField::Switch => 66,
            AstField::Tag => 67,
            AstField::Tok => 68,
            AstField::Type => 69,
            AstField::TypeParams => 70,
            AstField::Value => 71,
            AstField::Values => 72,
            AstField::FieldX => 73,
            AstField::FieldY => 74,
        };
        field_code_from_le_bytes(ordinal.to_le_bytes())
    }

    fn field_name(&self, field: AstField) -> NameText<'static> {
        NameText::from(<&'static str>::from(field))
    }

    fn field_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        field: Position,
    ) -> Option<Position> {
        let (mut last, mut before) = (None, None);
        for each in nodes(tree, field) {
            before = last;
            last = Some(each);
        }
        match last {
            Some(tag) if kind(tree, tag) == Kind::Node(Node::BasicLit) && before.is_some() => {
                before
            }
            other => other,
        }
    }

    fn field_names<'a>(
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        field: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let declared = self.field_type(tree, field);
        nodes(tree, field)
            .take_while(move |each| Some(*each) != declared)
            .filter(|each| kind(tree, *each) == Kind::Node(Node::Ident))
    }
}

impl<I: ryo_language::Instruments, S: SiblingsServicePort> super::interface::ClassifyRoles
    for RolesService<I, S>
{
    fn vocabulary(&self) -> ryo_language::FieldNames {
        ryo_language::FieldNames(
            AstField::iter()
                .map(|field| self.field_name(field))
                .collect(),
        )
    }

    fn classify(
        &self,
        tree: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
        source: ByteSlice<'_>,
        file: FileId,
    ) -> Count {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RoleClassifier.classify)
            )));
        let classified = std::cell::Cell::new(Count::from(0_usize));
        ryo_language::classify_written_fields(tree, self.fields_for(source, file, &classified));
        let total = classified.get();
        self.instruments.leave(start, &[]);
        total
    }
}
