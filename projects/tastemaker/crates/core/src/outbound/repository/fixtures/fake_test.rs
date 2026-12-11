//! The `repository` port's fake runs the port's contract.

use super::super::contract::check;
use super::RepositoryFake;

#[test]
fn succeeds() {
    let fake = RepositoryFake::of(&[]);
    let root = tastemaker_values::domain::files::types::MachinePath("/fake".into());
    check(&fake, &root);
    assert!(
        fake.directories
            .lock()
            .expect("directories lock")
            .get(&root)
            .is_some_and(|dirs| !dirs.contains(
                &tastemaker_values::domain::paths::types::RepoPath("contract/removed".into())
            )),
        "removed empty directory is cleared from fake.directories"
    );
}
