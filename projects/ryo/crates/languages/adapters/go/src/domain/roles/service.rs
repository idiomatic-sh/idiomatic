//! Go field names, numeric codes and field declaration components.

use super::interface::Roles;
use super::types::AstField;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::ReadSyntax as _;
use crate::domain::syntax::types::Kind;
use ryo_language::{FieldCode, NameText, Position, field_code_from_le_bytes};
use strum::IntoEnumIterator as _;

/// Go's field vocabulary.
#[derive(Clone, Debug)]
pub(crate) struct RolesService<I> {
    /// Kit shared with the field classifier.
    instruments: I,
}

impl<I: ryo_language::Instruments> RolesService<I> {
    /// Bind field projection to the provider.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl From<AstField> for FieldCode {
    fn from(field: AstField) -> Self {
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
}
impl<I: ryo_language::Instruments> Roles for RolesService<I> {
    fn field_name(&self, field: AstField) -> NameText<'static> {
        NameText::from(<&'static str>::from(field))
    }

    fn fields(&self) -> impl Iterator<Item = AstField> {
        AstField::iter()
    }

    fn field_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        field: Position,
    ) -> Option<Position> {
        let (mut last, mut before) = (None, None);
        for each in tree.nodes(field) {
            before = last;
            last = Some(each);
        }
        match last {
            Some(tag) if tree.kind(tag) == Kind::Node(Node::BasicLit) && before.is_some() => before,
            other => other,
        }
    }

    fn field_names<'a>(
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        field: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let declared = self.field_type(tree, field);
        tree.nodes(field)
            .take_while(move |each| Some(*each) != declared)
            .filter(|each| tree.kind(*each) == Kind::Node(Node::Ident))
    }
    fn write_fields<K>(
        &self,
        tree: &mut ryo_language::FileTreeWriter<'_, K>,
        role: impl Fn(&ryo_language::FileTree<K>, Position) -> AstField,
    ) -> ryo_language::Count
    where
        K: ryo_language::Instruments,
    {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RoleClassifier.classify)
            )));
        let count = std::cell::Cell::new(0_usize);
        ryo_language::classify_written_fields(tree, |table, at| {
            count.set(count.get().saturating_add(1));
            FieldCode::from(role(table, at))
        });
        self.instruments.leave(start, &[]);
        ryo_language::Count::from(count.get())
    }
}
