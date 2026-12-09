//! Unit tests for `FileResources` path/capture lookup and no-provider render refusal.

use super::types::FileResources;
use crate::scan::types::FileBytes;
use ryo_language::{FactSource, SourcePath};
use ryo_operators::{OperatorFault, RenderContext, RenderRequest, RenderRows as _, Resources as _};
use ryo_symbols::{FrozenDictionary, TextId};
use ryo_table::{CellWord, Position};

#[test]
fn resources_resolves_paths_and_refuses_render_without_numbered_file() {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let paths = [SourcePath::from("src/main.txt")];
    let mut resources = FileResources::<dyn FactSource> {
        symbols: &mut dict,
        paths: &paths,
        absent: TextId::from(0_u32),
        source: FileBytes::from(&b"hello"[..]),
        facts: None,
        file_words: None,
    };
    assert_eq!(
        <&[u8]>::from(resources.path(CellWord::from(0_u64))),
        b"src/main.txt"
    );
    assert_eq!(<&[u8]>::from(resources.path(CellWord::from(99_u64))), b"");
    let _capture = resources
        .capture_path(CellWord::from(0_u64))
        .expect("capture path");
    assert!(matches!(
        resources.capture_path(CellWord::from(99_u64)),
        Err(OperatorFault::UnboundCaptureFile)
    ));
    let ctx = RenderContext::from("expr".to_owned());
    let req = RenderRequest {
        node: Position::from(0_u32),
        context: &ctx,
    };
    let mut renderer = resources.renderer();
    let res = renderer.render(core::iter::once(req), |_| Ok(()));
    assert!(matches!(res, Err(OperatorFault::RenderRefused { .. })));
}
