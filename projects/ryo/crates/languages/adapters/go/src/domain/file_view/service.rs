//! Implementation of `FileView`.

use super::interface::FileView;
use super::types::{GoFillScratch, WalkWords};
use ryo_language::Dictionary;
use std::cell::RefCell;

/// Stateless service implementing `FileView`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FileViewService;

impl FileView for FileViewService {
    fn words<'w>(
        &self,
        dictionary: &'w mut Dictionary,
        scratch: &'w mut GoFillScratch,
    ) -> WalkWords<'w> {
        WalkWords {
            dictionary: RefCell::new(dictionary),
            dotted: RefCell::new(&mut scratch.dotted),
        }
    }
}
