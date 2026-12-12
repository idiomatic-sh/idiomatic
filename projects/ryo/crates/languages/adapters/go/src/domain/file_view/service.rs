//! Implementation of `FileView`.

use super::interface::{FileView, OpenFile};
use super::types::{FileViews, GoFile, GoFillScratch, WalkWords, WalkedTree};
use crate::domain::language::types::GoFileKind;
use ryo_language::Dictionary;
use std::cell::RefCell;

/// Stateless service implementing `FileView`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FileViewService;

impl FileView for FileViewService {
    type Opener<I: ryo_language::Instruments> = FileViews<I>;

    fn opener<I>(&self, instruments: I) -> Self::Opener<I>
    where
        I: ryo_language::Instruments,
    {
        FileViews { instruments }
    }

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

impl<I: ryo_language::Instruments> OpenFile for FileViews<I> {
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut GoFillScratch,
        file_kind: GoFileKind,
    ) -> GoFile<'f> {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::GoPoint::WalkFinished,
        ));
        let finished_tree = ryo_language::finished(writer);
        let view = GoFile {
            tree: WalkedTree {
                table: finished_tree,
                source: request.source,
                file: request.file,
            },
            file_kind,
            scratch,
        };
        self.instruments.leave(start, &[]);
        view
    }
}
