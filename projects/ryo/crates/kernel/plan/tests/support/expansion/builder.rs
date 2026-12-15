//! Assemble the real expansion graph outside allocation measurements.
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, OperatorItems};
use ryo_plan::expansion::interface::ExpansionServicePort;
use ryo_plan::lower::types::PackPrograms;
use ryo_relations::CatalogService;
use ryo_ryoql::ParsedModules;
pub(crate) fn empty_pack() -> (impl ExpansionServicePort, PackPrograms) {
    let arguments = ryo_plan::factory::new(Off).arguments();
    let parsers = ryo_plan::factory::new((arguments.clone(), Off)).parsers();
    let text = ryo_plan::factory::new((arguments.clone(), parsers.clone(), Off)).text_ops();
    let calls = ryo_plan::factory::new((arguments.clone(), parsers, text, Off)).operator_calls();
    let catalog = OperatorCatalogService::new(OperatorItems::all(), Off);
    let service =
        ryo_plan::factory::new((CatalogService, catalog, arguments, calls, Off)).expansion();
    let pack = PackPrograms {
        rules: vec![],
        fragments: ParsedModules::default(),
    };
    (service, pack)
}
