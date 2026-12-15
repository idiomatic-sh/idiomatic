//! Worker-local prepared step shape.

use ryo_table::table::schema::Shape;
use std::marker::PhantomData;
use std::rc::Rc;

/// A step's prepared shape: a clone of the shared `Shape`, bound to one worker thread (`!Send`).
#[derive(Debug)]
pub(crate) struct PreparedShape {
    /// Cloned shared shape handle for this step.
    pub(crate) shape: Shape,
    /// Marker preventing `PreparedShape` from crossing worker threads.
    pub(super) _not_send: PhantomData<Rc<()>>,
}
