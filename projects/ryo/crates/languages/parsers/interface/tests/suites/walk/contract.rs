//! External public contract checks for `ryo_parser::walk`.

use instrumentation::Off;
use ryo_parser::tree::interface::TreeServicePort as _;
use ryo_parser::tree::schema::{NodeIndex, SourceOffset};
use ryo_parser::tree::types::{FlatNode, ParserSource, SourceSpan};
use ryo_parser::walk::concepts::visitor::interface::VisitorServicePort;
use ryo_parser::walk::interface::WalkServicePort as _;
use ryo_parser::walk::types::{Control, Interest};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    Root,
    Leaf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Field {
    None,
}

struct CountingVisitor {
    count: usize,
}

impl VisitorServicePort<Kind, Field> for CountingVisitor {
    type Error = ();

    fn interest(&self, _kind: Kind) -> Interest {
        Interest::Visit
    }

    fn enter(&mut self, _index: NodeIndex, _node: FlatNode<Kind, Field>) -> Result<Control, ()> {
        self.count += 1_usize;
        Ok(Control::Descend)
    }

    fn enter_ancestor(&mut self, _index: NodeIndex, _kind: Kind) -> Result<Control, ()> {
        self.count += 1_usize;
        Ok(Control::Descend)
    }

    fn visit_leaf(&mut self, _index: NodeIndex, _node: FlatNode<Kind, Field>) -> Result<(), ()> {
        self.count += 1_usize;
        Ok(())
    }

    fn leave(&mut self, _index: NodeIndex) {
        self.count += 1_usize;
    }
}

#[test]
fn public_contract() {
    let tree_svc = ryo_parser::tree::factory::new(Off);
    let source = ParserSource::from("ab");
    let mut builder = tree_svc.empty_builder();
    let root = tree_svc
        .open_node(&mut builder, Kind::Root, Field::None, SourceOffset::ZERO)
        .expect("open root");
    let _leaf = tree_svc
        .push_leaf(
            &mut builder,
            Kind::Leaf,
            Field::None,
            SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(2_u32)),
        )
        .expect("push leaf");
    let _closed = tree_svc
        .close_node(&mut builder, root, SourceOffset::from(2_u32))
        .expect("close root");
    let validated = tree_svc
        .finish_builder(&mut builder, source)
        .expect("validate");

    let mut visitor = CountingVisitor { count: 0_usize };
    ryo_parser::walk::factory::new(Off, &mut visitor)
        .walk_validated(validated)
        .expect("walk_validated");
    assert_eq!(visitor.count, 3_usize);
}
