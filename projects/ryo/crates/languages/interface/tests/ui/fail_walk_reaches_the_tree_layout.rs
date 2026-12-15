//! walk_reaches_the_tree_layout: the compiler rejects this.

use ryo_language::FileColumns;

fn inspect(columns: &FileColumns) {
    let _ = &columns.kind;
}

fn main() {
    let _ = inspect;
}
