//! Configure the provider's classification pass.
use super::interface::ShapeClassesServicePort;
use crate::author::concepts::element_reads::interface::ElementReadsServicePort;
use crate::author::concepts::keys::interface::KeysServicePort;
use crate::author::concepts::shapes::types::{ShapeKey, ShapeStep};
use ryo_table::table::types::Position;

use super::service::ShapeClassesService;
use instrumentation::Instruments;
/// Bind the provider, syntax reader and key policy to one recorder.
pub fn new<I, K, R, B>(instruments: I, keys: K, reads: R, build: B) -> impl ShapeClassesServicePort
where
    I: Instruments,
    K: KeysServicePort,
    R: ElementReadsServicePort,
    B: FnMut(Position, &mut ShapeKey<'_>) -> ShapeStep,
{
    ShapeClassesService::new(instruments, keys, reads, build)
}
