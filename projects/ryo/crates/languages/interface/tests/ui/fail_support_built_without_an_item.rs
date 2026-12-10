//! support_built_without_an_item: the compiler rejects this.

use ryo_language::Support;

fn main() {
    let _support: Support<()> = Support(());
}
