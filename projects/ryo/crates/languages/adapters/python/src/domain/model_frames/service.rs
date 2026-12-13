//! The frame interpreter maintains sparse environments for the flow pass. A frame holds only the names it wrote over the frame it was opened from; the arms of alternatives
//! are joined as sets.

use super::interface::{FrameEvents, ModelFrames};
use super::types::OpenBranch;
use crate::domain::model::types::{BindingAction, BindingSchedule};
use ryo_language::Integer;

use super::types::{
    Doubt, FlowFrame, FrameCode, FrameModel, NameAbsence, ReachPlace, Reaching, SlotKey,
};
use crate::domain::model_lexical::types::NamespaceKey;
use ryo_language::{Count, Position};

/// Writes what `frame` holds of `key`.
fn store(model: &mut FrameModel, frame: FrameCode, key: NamespaceKey, value: Reaching) {
    if model.slots.insert(SlotKey { frame, key }, value).is_none()
        && let Some(written) = model.frames.get_mut(usize::from(frame))
    {
        written.touched.push(key);
    }
}

/// The end of the arena.
fn arena_end(model: &FrameModel) -> ReachPlace {
    ReachPlace(u32::try_from(model.arena.len()).unwrap_or(u32::MAX))
}

/// The `model_frames` concept's implementation.
#[derive(Clone, Debug)]
pub(crate) struct ModelFramesService<I> {
    /// Kit selected by the provider for frame traversal.
    instruments: I,
}
impl<I: ryo_language::Instruments> ModelFramesService<I> {
    /// Bind the provider's measuring kit to schedule traversal.
    #[must_use = "returns the bound frame interpreter"]
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Open, join and retire the environments in the same order as the binding actions.
    fn run_schedule(
        &self,
        events: &mut impl FrameEvents,
        schedule: &BindingSchedule,
    ) -> Option<()> {
        let mut frame: Option<FrameCode> = None;
        let mut later = 0_usize;
        for (cursor, step) in schedule.steps.iter().enumerate() {
            let model = events.control();
            match step.action {
                BindingAction::BeginPhase => {
                    let parent = if cursor == 0 {
                        None
                    } else {
                        let task = schedule.phases.get(later)?;
                        later = later.saturating_add(1);
                        let found = model.phase_frames.get(&task.parent).copied()?;
                        events.begin_phase(task.kind);
                        Some(found)
                    };
                    frame = Some(self.open(&mut events.control().frames, parent));
                }
                BindingAction::EndPhase => {
                    if !model.branches.is_empty() {
                        return None;
                    }
                    if let Some(finished) = frame.take() {
                        let _: Option<FrameCode> =
                            model.phase_frames.insert(step.occurrence, finished);
                    }
                }
                BindingAction::BeginAlternatives => {
                    let current = frame?;
                    model.branches.push(OpenBranch {
                        target: current,
                        arms: Count::from(model.arms.len()),
                    });
                    frame = Some(self.open(&mut model.frames, Some(current)));
                }
                BindingAction::NextAlternative => {
                    let (Some(branch), Some(arm)) = (model.branches.last().copied(), frame) else {
                        return None;
                    };
                    model.arms.push(arm);
                    frame = Some(self.open(&mut model.frames, Some(branch.target)));
                }
                BindingAction::EndAlternatives => {
                    let (Some(branch), Some(arm)) = (model.branches.pop(), frame) else {
                        return None;
                    };
                    model.arms.push(arm);
                    self.join(
                        &mut model.frames,
                        branch.target,
                        model.arms.get(usize::from(branch.arms)..)?,
                    );
                    model.arms.truncate(usize::from(branch.arms));
                    frame = Some(branch.target);
                }
                BindingAction::Read
                | BindingAction::Bind
                | BindingAction::Annotation
                | BindingAction::Delete
                | BindingAction::Cleanup
                | BindingAction::Global
                | BindingAction::Nonlocal => {
                    let current = frame?;
                    let ordinal = Integer::from(i64::try_from(cursor).unwrap_or(i64::MAX));
                    events.observe(current, *step, ordinal);
                }
            }
        }
        Some(())
    }
}
impl<I: ryo_language::Instruments> ModelFrames for ModelFramesService<I> {
    fn interpret(&self, events: &mut impl FrameEvents, schedule: &BindingSchedule) -> Option<()> {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                // Preserve the published replay identity of the previously separate pass.
                stringify!(FrameInterpreter.interpret)
            )));
        let result = self.run_schedule(events, schedule);
        self.instruments.leave(mark, &[]);
        result
    }
    fn clear(&self, model: &mut FrameModel) {
        model.active = Count::from(0);
        model.slots.clear();
        model.arena.clear();
    }

    fn open(&self, model: &mut FrameModel, parent: Option<FrameCode>) -> FrameCode {
        let code = FrameCode(u32::try_from(usize::from(model.active)).unwrap_or(u32::MAX));
        model.active = Count::from(usize::from(model.active).saturating_add(1));
        if let Some(frame) = model.frames.get_mut(usize::from(code)) {
            frame.parent = parent;
            frame.touched.clear();
            frame.hazards.clear();
        } else {
            model.frames.push(FlowFrame {
                parent,
                touched: Vec::new(),
                hazards: Vec::new(),
            });
        }
        code
    }

    fn lookup(&self, model: &FrameModel, frame: FrameCode, key: NamespaceKey) -> Option<Reaching> {
        let mut current = frame;
        loop {
            if let Some(found) = model.slots.get(&SlotKey {
                frame: current,
                key,
            }) {
                return Some(*found);
            }
            current = model.frames.get(usize::from(current))?.parent?;
        }
    }

    fn assign(
        &self,
        model: &mut FrameModel,
        frame: FrameCode,
        key: NamespaceKey,
        definition: Position,
        absence: NameAbsence,
    ) {
        let start = arena_end(model);
        model.arena.push(definition);
        let end = arena_end(model);
        store(
            model,
            frame,
            key,
            Reaching {
                start,
                end,
                absence,
                doubt: Doubt::Certain,
            },
        );
    }

    fn delete(&self, model: &mut FrameModel, frame: FrameCode, key: NamespaceKey) {
        let end = arena_end(model);
        store(
            model,
            frame,
            key,
            Reaching {
                start: end,
                end,
                absence: NameAbsence::Absent,
                doubt: Doubt::Certain,
            },
        );
    }

    fn wildcard(&self, model: &mut FrameModel, frame: FrameCode, scope: Position) {
        if let Some(written) = model.frames.get_mut(usize::from(frame))
            && !written.hazards.contains(&scope)
        {
            written.hazards.push(scope);
        }
    }

    fn wildcard_frame(
        &self,
        model: &FrameModel,
        frame: FrameCode,
        scope: Position,
    ) -> Option<FrameCode> {
        let mut current = frame;
        loop {
            let found = model.frames.get(usize::from(current))?;
            if found.hazards.contains(&scope) {
                return Some(current);
            }
            current = found.parent?;
        }
    }

    fn join(&self, model: &mut FrameModel, target: FrameCode, arms: &[FrameCode]) {
        let mut keys = std::mem::take(&mut model.keys);
        keys.clear();
        for arm in arms.iter().copied() {
            let Some(hazards) = model
                .frames
                .get_mut(usize::from(arm))
                .map(|frame| std::mem::take(&mut frame.hazards))
            else {
                continue;
            };
            for scope in &hazards {
                self.wildcard(model, target, *scope);
            }
            if let Some(frame) = model.frames.get_mut(usize::from(arm)) {
                frame.hazards = hazards;
                if arm != target {
                    keys.extend_from_slice(&frame.touched);
                }
            }
        }
        keys.sort_unstable();
        keys.dedup();
        let mut union = std::mem::take(&mut model.union);
        for key in &keys {
            union.clear();
            let mut absent = false;
            let mut uncertain = false;
            for arm in arms.iter().copied() {
                if let Some(found) = self.lookup(model, arm, *key) {
                    union.extend_from_slice(
                        model
                            .arena
                            .get(usize::from(found.start)..usize::from(found.end))
                            .unwrap_or_default(),
                    );
                    absent |= found.absence == NameAbsence::Absent;
                    uncertain |= found.doubt == Doubt::Uncertain;
                } else {
                    absent = true;
                }
            }
            union.sort_unstable();
            union.dedup();
            let start = arena_end(model);
            model.arena.extend_from_slice(&union);
            let end = arena_end(model);
            store(
                model,
                target,
                *key,
                Reaching {
                    start,
                    end,
                    absence: if absent {
                        NameAbsence::Absent
                    } else {
                        NameAbsence::Present
                    },
                    doubt: if uncertain {
                        Doubt::Uncertain
                    } else {
                        Doubt::Certain
                    },
                },
            );
        }
        model.union = union;
        model.keys = keys;
    }
}
