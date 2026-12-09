//! The native representation of each tree word round-trips without loss.

use super::{
    ChildOrdinal, DiagnosticCode, ExpansionId, Extent, FieldCode, FileTree, FileTreeStorage, Flags,
    KindBits, KindsBitmap, KindsPresent, MaskWord, PropertyId,
};

impl<I> From<FileTreeStorage<I>> for FileTree<I> {
    fn from(storage: FileTreeStorage<I>) -> Self {
        Self(storage)
    }
}

impl<I> AsRef<FileTreeStorage<I>> for FileTree<I> {
    fn as_ref(&self) -> &FileTreeStorage<I> {
        &self.0
    }
}

impl<I> AsMut<FileTreeStorage<I>> for FileTree<I> {
    fn as_mut(&mut self) -> &mut FileTreeStorage<I> {
        &mut self.0
    }
}

impl From<KindsBitmap> for KindsPresent {
    fn from(bitmap: KindsBitmap) -> Self {
        Self(bitmap)
    }
}

impl AsRef<KindsBitmap> for KindsPresent {
    fn as_ref(&self) -> &KindsBitmap {
        &self.0
    }
}

impl AsMut<KindsBitmap> for KindsPresent {
    fn as_mut(&mut self) -> &mut KindsBitmap {
        &mut self.0
    }
}

impl From<u64> for MaskWord {
    fn from(value: u64) -> Self {
        Self(value)
    }
}
impl From<MaskWord> for u64 {
    fn from(value: MaskWord) -> Self {
        value.0
    }
}

impl From<u32> for ChildOrdinal {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<ChildOrdinal> for u32 {
    fn from(value: ChildOrdinal) -> Self {
        value.0
    }
}

impl From<&'static str> for DiagnosticCode {
    fn from(value: &'static str) -> Self {
        Self(value)
    }
}
impl From<DiagnosticCode> for &'static str {
    fn from(value: DiagnosticCode) -> Self {
        value.0
    }
}

impl From<u32> for ExpansionId {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<ExpansionId> for u32 {
    fn from(value: ExpansionId) -> Self {
        value.0
    }
}

impl From<u32> for Extent {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<Extent> for u32 {
    fn from(value: Extent) -> Self {
        value.0
    }
}

impl From<u16> for FieldCode {
    fn from(value: u16) -> Self {
        Self(value)
    }
}
impl From<FieldCode> for u16 {
    fn from(value: FieldCode) -> Self {
        value.0
    }
}

impl From<u16> for Flags {
    fn from(value: u16) -> Self {
        Self(value)
    }
}
impl From<Flags> for u16 {
    fn from(value: Flags) -> Self {
        value.0
    }
}

impl From<u16> for KindBits {
    fn from(value: u16) -> Self {
        Self(value)
    }
}
impl From<KindBits> for u16 {
    fn from(value: KindBits) -> Self {
        value.0
    }
}

impl From<u16> for PropertyId {
    fn from(value: u16) -> Self {
        Self(value)
    }
}
impl From<PropertyId> for u16 {
    fn from(value: PropertyId) -> Self {
        value.0
    }
}
