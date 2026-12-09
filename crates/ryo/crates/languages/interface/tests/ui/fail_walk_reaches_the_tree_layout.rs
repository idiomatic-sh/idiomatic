//! walk_reaches_the_tree_layout: the compiler rejects this.

use ryo_language::FileTreeWriter;

fn inspect(writer: &mut FileTreeWriter<'_>) {
    let _ = &writer.tree;
}

fn main() {
    let _ = inspect;
}
