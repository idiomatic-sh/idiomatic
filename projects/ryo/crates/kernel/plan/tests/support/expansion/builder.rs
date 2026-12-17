//! Assemble the real expansion graph outside allocation measurements.

use crate::graph as setup;
use instrumentation::Off;
use ryo_plan::expansion::interface::ExpansionServicePort;
use ryo_plan::lower::types::PackPrograms;
use ryo_ryoql::parse::types::ParsedModules;

pub(crate) fn empty_pack() -> (impl ExpansionServicePort, PackPrograms) {
    let arguments = ryo_plan::arguments::factory::new(Off);
    let parsers = ryo_plan::parsers::factory::new(arguments.clone(), Off);
    let text = ryo_plan::text_ops::factory::new(arguments.clone(), parsers.clone(), Off);
    let calls = ryo_plan::operators::factory::new(arguments.clone(), parsers, text, Off);
    let catalog = setup::operators(Off);
    let service = setup::expand(setup::relations(Off), catalog, arguments, calls, Off);
    let pack = PackPrograms {
        rules: vec![],
        fragments: ParsedModules::default(),
    };
    (service, pack)
}
