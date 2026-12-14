//! Field lookup over Go declarations.
use super::interface::FieldsServicePort;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind, nodes};
use crate::domain::syntax::types::Kind;
use ryo_language::Position;

/// Read fields from a Go syntax tree.
#[derive(Clone, Debug)]
pub(super) struct FieldsService<I> {
    /// Worker recorder.
    instruments: I,
}
impl<I: ryo_language::Instruments> FieldsService<I> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: ryo_language::Instruments> FieldsServicePort for FieldsService<I> {
    fn field_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        field: Position,
    ) -> Option<Position> {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FieldsService.field_type)
            )),
            || {
                let (mut last, mut before) = (None, None);
                for each in nodes(tree, field) {
                    before = last;
                    last = Some(each);
                }
                match last {
                    Some(tag)
                        if kind(tree, tag) == Kind::Node(Node::BasicLit) && before.is_some() =>
                    {
                        before
                    }
                    other => other,
                }
            },
        )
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
