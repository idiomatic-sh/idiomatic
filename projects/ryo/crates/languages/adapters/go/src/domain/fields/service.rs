//! Field lookup over Go declarations.

use super::interface::FieldsServicePort;
use super::types::FieldType;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::ChildNodes;
use crate::domain::syntax::types::Kind;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;
/// Read fields from a Go syntax tree.
#[derive(Clone, Debug)]
pub(super) struct FieldsService<I> {
    /// Worker recorder.
    instruments: I,
}
impl<I: Instruments> FieldsService<I> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> FieldsServicePort for FieldsService<I> {
    fn field_type(&self, tree: &WalkedTree<'_>, field: Position) -> FieldType {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FieldsService.field_type)
            )),
            || {
                let (mut last, mut before) = (None, None);
                for each in ChildNodes::from((tree.table, field)) {
                    before = last;
                    last = Some(each);
                }
                match last {
                    Some(tag)
                        if Kind::from((tree.table, tag)) == Kind::Node(Node::BasicLit)
                            && before.is_some() =>
                    {
                        before
                    }
                    other => other,
                }
                .into()
            },
        )
    }

    fn field_names<'a>(
        &self,
        tree: &'a WalkedTree<'_>,
        field: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let declared = Option::from(self.field_type(tree, field));
        ChildNodes::from((tree.table, field))
            .take_while(move |each| Some(*each) != declared)
            .filter(|each| Kind::from((tree.table, *each)) == Kind::Node(Node::Ident))
    }
}
