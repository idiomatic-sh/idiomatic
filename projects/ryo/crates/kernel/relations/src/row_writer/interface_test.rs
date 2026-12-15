//! Partial and completed rows use the same typed writer.
use crate::catalog::types::SyntaxChildRow;
use crate::{
    cells::types::FileId,
    row_writer::interface::{RowWriter, RowsServicePort},
    row_writer::types::{Missing, ReportText},
};

#[derive(Debug, PartialEq)]
enum Event {
    Row(u64, u64),
    Partial(FileId, String, Missing),
}
struct Sink {
    current: FileId,
    events: Vec<Event>,
}
trait Receive {
    fn receive(self, sink: &mut Sink);
}
macro_rules! receive {
    (SyntaxChild $m:ident $r:ident) => {
        impl Receive for crate::catalog::types::$r {
            fn receive(self, sink: &mut Sink) {
                sink.events
                    .push(Event::Row(self.parent.into(), self.child.into()));
            }
        }
    };
    ($i:ident $m:ident $r:ident) => {
        impl Receive for crate::catalog::types::$r {
            fn receive(self, _sink: &mut Sink) {
                panic!("unexpected row {}", stringify!($i));
            }
        }
    };
}
macro_rules! receive_all {($( $g:ident { $( $i:ident $m:ident $r:ident $c:ident; )* } )*)=>{$($(receive!($i $m $r);)*)*};}
crate::each_relation!(receive_all);
impl<R: Receive> RowsServicePort<R> for Sink {
    fn write(&mut self, row: R) {
        row.receive(self);
    }
    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        <Self as RowsServicePort<R>>::partial_at(self, self.current, report, missing);
    }
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        self.events.push(Event::Partial(
            file,
            <&str>::from(report).to_owned(),
            missing,
        ));
    }
}
#[test]
fn typed_writer_preserves_rows_and_reports() {
    fn drive(writer: &mut impl RowWriter) {
        let row = |parent: u64, child: u64| SyntaxChildRow {
            parent: parent.into(),
            child: child.into(),
            ordinal: 0_i64.into(),
            field: 0_u32.into(),
            file: 1_u32.into(),
        };
        writer.write(row(10, 11));
        RowsServicePort::<SyntaxChildRow>::partial(writer, "first".into(), Missing::Any);
        RowsServicePort::<SyntaxChildRow>::partial(
            writer,
            "second".into(),
            Missing::Kind("token".into()),
        );
        writer.write(row(20, 21));
        RowsServicePort::<SyntaxChildRow>::partial_at(
            writer,
            2_u32.into(),
            "third".into(),
            Missing::Any,
        );
        RowsServicePort::<SyntaxChildRow>::partial_at(
            writer,
            3_u32.into(),
            "fourth".into(),
            Missing::Kind("token".into()),
        );
    }
    let mut sink = Sink {
        current: 1_u32.into(),
        events: Vec::new(),
    };
    drive(&mut sink);
    assert_eq!(
        sink.events,
        [
            Event::Row(10, 11),
            Event::Partial(1_u32.into(), "first".into(), Missing::Any),
            Event::Partial(1_u32.into(), "second".into(), Missing::Kind("token".into())),
            Event::Row(20, 21),
            Event::Partial(2_u32.into(), "third".into(), Missing::Any),
            Event::Partial(3_u32.into(), "fourth".into(), Missing::Kind("token".into()))
        ]
    );
}
