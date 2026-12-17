//! Check both ends of file-number conversion.
use super::schema::CheckedFileId;
use ryo_relations::cells::types::FileId;
use ryo_table::table::errors::TableError;
use ryo_table::table::types::Count;
#[test]
fn maximum_file_id_and_overflow() {
    let upper = usize::try_from(u32::MAX).expect("file index");
    assert_eq!(
        CheckedFileId::try_from(Count::from(upper)),
        Ok(CheckedFileId(FileId::from(u32::MAX)))
    );
    if let Some(next) = upper.checked_add(1_usize) {
        assert_eq!(
            CheckedFileId::try_from(Count::from(next)),
            Err(TableError::TooManyRows)
        );
    }
}
