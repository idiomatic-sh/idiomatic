//! Provider-contract replay with routing preconditions and report validation outside timing.
use crate::connection_fake::ConnProject;
use crate::language_capture::FixtureFile;
use crate::numbered_fake::BatchWalk;
use instrumentation::Off;
use ryo_language::{
    BrokenManifestProbe, ByteSlice, CatalogService, DictionaryFactory, FileTreeFactory,
    FillService, HeapBytes, ParseMemory as _, ParseMemoryMetrics as _, ParseMemoryReport,
    ParseMemorySample, ParseMemoryService, PerFileSupport, RenderSupport, ScratchShrinkSample,
    SourcePath,
};
use ryo_replay::{RecordingKit, ReplayCase, ReplayError};

impl crate::walk_requests::ParseMemoryReplay {
    /// Verify the registered provider against the input before collecting heap readings.
    pub(crate) fn validate_provider(file: &FixtureFile) -> Result<(), ReplayError> {
        // Supply all four route IDs, even the one the detector must refuse.
        // Keep the timed one-file map and its recorder independent of these visits.
        let walk = BatchWalk {
            files: (0_u32..4_u32)
                .map(|number| (number, file.clone()))
                .collect(),
            fills: FillService::new(CatalogService, Off),
        };
        let linked = ryo_language::link!(
            "bench-lang",
            walk: walk,
            project: ConnProject,
            dictionaries: DictionaryFactory::new(Off),
            instruments: Off,
        )
        .map_err(|err| ReplayError::new(err.to_string()))?;
        let checker = ParseMemoryService::new(&linked, FileTreeFactory::new(Off), &Off);
        let path = SourcePath::from(file.path.as_str());
        let input = ByteSlice::from(file.source.as_slice());
        checker
            .check_naming_routing(path, SourcePath::from("contract.foreign"), input)
            .map_err(|err| ReplayError::new(format!("fixture routing failed: {err}")))?;
        checker
            .check_render_capability(path, input, RenderSupport::Unsupported)
            .map_err(|err| ReplayError::new(format!("fixture rendering failed: {err}")))?;
        checker
            .check_project_wanted_gate(
                BrokenManifestProbe::Broken {
                    path: SourcePath::from("Cargo.toml"),
                    text: ByteSlice::from(b"[package".as_slice()),
                },
                PerFileSupport::Unsupported,
            )
            .map_err(|err| ReplayError::new(format!("fixture project gate failed: {err}")))
    }

    /// Check both derived values alongside the raw observations in the captured answer.
    pub(crate) fn format_report(report: &ParseMemoryReport, calls: usize) -> String {
        format!(
            "{} {} {} {} {} {} {calls}",
            usize::from(report.source_bytes),
            usize::from(report.peak_heap_bytes),
            usize::from(report.element_count),
            u32::from(report.max_multiplier),
            usize::from(report.budget_bytes()),
            usize::from(report.multiplier_hundredths())
        )
    }
    /// Measure one prepared sample through the production walk service.
    pub(crate) fn measure(
        (linked, source, ceiling, peaks, kit): &mut <Self as ReplayCase<RecordingKit>>::Prepared,
    ) -> <Self as ReplayCase<RecordingKit>>::Output<'_> {
        let mut calls = 0_usize;
        let result = ParseMemoryService::new(linked, FileTreeFactory::new(kit.clone()), kit)
            .check_multiplier(
                ParseMemorySample {
                    path: SourcePath::from("contract.fixture"),
                    source: ByteSlice::from(source.as_slice()),
                    max_multiplier: *ceiling,
                },
                || {
                    let bytes = peaks.get(calls).copied().unwrap_or(usize::MAX);
                    calls += 1;
                    HeapBytes::from(bytes)
                },
            );
        (result, calls)
    }
}

impl crate::walk_requests::ScratchReplay {
    /// Measure one prepared sample through the production walk service.
    pub(crate) fn measure(
        (linked, large, tiny, limit, live, kit): &mut <Self as ReplayCase<RecordingKit>>::Prepared,
    ) -> <Self as ReplayCase<RecordingKit>>::Output<'_> {
        let mut calls = 0_usize;
        let result = ParseMemoryService::new(linked, FileTreeFactory::new(kit.clone()), kit)
            .check_scratch_high_water_shrink(
                ScratchShrinkSample {
                    path: SourcePath::from("contract.fixture"),
                    large_source: ByteSlice::from(large.as_slice()),
                    tiny_source: ByteSlice::from(tiny.as_slice()),
                    max_retained_bytes: *limit,
                },
                || {
                    let bytes = live.get(calls).copied().unwrap_or(usize::MAX);
                    calls += 1;
                    HeapBytes::from(bytes)
                },
            );
        (result, calls)
    }
}
