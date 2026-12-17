//! Resolve repeated inventory inputs against shared paths.
use super::schema::NumberedInventory;
use crate::cross_file::concepts::joined::types::ShardPaths;
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_relations::cells::types::FileId;
use ryo_table::table::types::Count;
#[test]
fn number_inventory_assigns_and_reuses_path_ordinals() {
    let base_ids = FxHashMap::default();
    let mut paths = ShardPaths::borrowing(&[], &base_ids);
    let inv = [
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ];
    let n1 = NumberedInventory::try_from((&inv[..], &mut paths))
        .expect("n1 ok")
        .0;
    let n2 = NumberedInventory::try_from((&inv[..], &mut paths))
        .expect("n2 ok")
        .0;
    assert_eq!(n1, vec![FileId::from(0_u32), FileId::from(1_u32)]);
    assert_eq!(n2, vec![FileId::from(0_u32), FileId::from(1_u32)]);
    assert_eq!(Count::from(&paths), Count::from(2_usize));
}
