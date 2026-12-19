//! Select the worker recorder and reset measurement.
use super::interface::BuffersServicePort;
use super::service::BuffersService;
use ryo_language::{Instruments, PointName};
/// Bind a reset point to the reader's recorder.
pub(crate) fn new(instruments: impl Instruments, point: PointName) -> impl BuffersServicePort {
    BuffersService::new(instruments, point)
}
