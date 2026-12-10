//! [`LoadPort`] adapter forwarding each group in order to `ryo_programs::Load`.

use crate::outbound::load::interface::LoadPort;
use crate::outbound::load::types::{LoadCount, LoadGroups, LoadOutcome, LoadPoint};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_programs::{Load, LoadRequest, LoadedRules, PackSource, RuleSource};

/// Adapter wrapping `ryo_programs::Load` to lower each missing compatible group in order.
#[derive(Debug)]
pub(crate) struct LoadProgramsAdapter<L, I> {
    /// Underlying `ryo_programs::Load` collaborator.
    loader: L,
    /// Injected measurement kit.
    instruments: I,
}

impl<L, I> LoadProgramsAdapter<L, I> {
    /// Builds a `programs` load adapter over `loader` and `instruments`.
    #[must_use = "use the constructed programs load adapter as a LoadPort"]
    pub(crate) const fn new(loader: L, instruments: I) -> Self {
        Self {
            loader,
            instruments,
        }
    }
}

impl<L: Load, I: Instruments> LoadPort for LoadProgramsAdapter<L, I> {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        let envelope_point = PointName::from(LoadPoint::Groups);
        let envelope_start = self.instruments.enter(envelope_point);

        let mut results = Vec::with_capacity(groups.groups.len());
        let group_point = PointName::from(LoadPoint::Group);

        for group in groups.groups {
            let per_pack_rules: Vec<Vec<RuleSource<'_>>> = group
                .packs
                .iter()
                .map(|pack| {
                    pack.rules
                        .iter()
                        .map(|rule| RuleSource {
                            rule: rule.rule,
                            role: rule.role,
                            text: rule.text,
                            parameters: rule.parameters,
                            observes: rule.observes,
                            ordinal: rule.ordinal,
                            tables: rule.tables,
                        })
                        .collect()
                })
                .collect();
            let packs: Vec<PackSource<'_>> = group
                .packs
                .iter()
                .zip(per_pack_rules.iter())
                .map(|(pack, rules)| PackSource {
                    modules: pack.modules,
                    rules: rules.as_slice(),
                })
                .collect();
            let request = LoadRequest {
                packs: packs.as_slice(),
                hosted: group.hosted,
                languages: group.languages,
            };

            let group_start = self.instruments.enter(group_point);
            let loaded = self.loader.load(request);
            self.instruments.leave(group_start, &[]);
            results.push(loaded);
        }

        let outcome = if results.is_empty() {
            LoadOutcome::Empty
        } else {
            LoadOutcome::Loaded
        };
        self.instruments
            .outcome(envelope_point, OutcomeName::from(outcome));
        let counts = [MeasurementCount {
            name: CountName::from(LoadCount::Groups),
            value: CountAmount::from(u64::try_from(results.len()).unwrap_or(u64::MAX)),
        }];
        self.instruments.leave(envelope_start, &counts);
        results
    }
}
