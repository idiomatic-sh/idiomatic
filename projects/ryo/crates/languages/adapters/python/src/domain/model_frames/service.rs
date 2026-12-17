//! The frame interpreter maintains sparse environments for the flow pass. Each frame records
//! only names written in that frame. Alternative arms are joined as sets.
use super::interface::{FrameLookupServicePort, FrameTraversalServicePort, ModelFramesServicePort};
use super::types::{
    Doubt, FlowFrame, FrameAction, FrameCode, FrameCursor, FrameModel, FrameState, NameAbsence,
    OpenBranch, ReachPlace, Reaching, SlotKey,
};
use crate::domain::model::types::{BindingAction, BindingSchedule};
use crate::domain::model_lexical::types::NamespaceKey;
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::PointName;
use ryo_language::Position;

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
pub(super) struct ModelFramesService<I, S = ()> {
    /// Active cursor only for the duration of a borrowed traversal.
    cursor: S,
    /// Kit selected by the provider for frame traversal.
    instruments: I,
}
impl<I: Instruments> ModelFramesService<I> {
    /// Bind the provider's measuring kit to schedule traversal.
    #[must_use = "returns the bound frame interpreter"]
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            instruments,
            cursor: (),
        }
    }
}
impl<I: Instruments> ModelFramesServicePort for ModelFramesService<I> {
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Traversal<'s>
        = ModelFramesService<&'s I, FrameCursor<'s, Self, I>>
    where
        Self: 's;
    fn interpret<'s>(
        &'s self,
        schedule: &'s BindingSchedule,
    ) -> impl FrameTraversalServicePort + 's {
        Self::Traversal::from((self, schedule))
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

impl<'s, F: ModelFramesServicePort<Recorder = I>, I: Instruments> From<(&'s F, &'s BindingSchedule)>
    for ModelFramesService<&'s I, FrameCursor<'s, F, I>>
{
    fn from((worker, schedule): (&'s F, &'s BindingSchedule)) -> Self {
        let mark = worker.instruments().enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            // Preserve the published replay identity of the previously separate pass.
            stringify!(FrameInterpreter.interpret)
        )));
        Self {
            instruments: worker.instruments(),
            cursor: FrameCursor {
                frames: worker,
                instruments: worker.instruments(),
                mark: Some(mark),
                steps: schedule.steps.iter().enumerate(),
                phases: schedule.phases.iter(),
                frame: None,
                phase: None,
            },
        }
    }
}
impl<F: ModelFramesServicePort, I: Instruments> FrameTraversalServicePort
    for ModelFramesService<&I, FrameCursor<'_, F, I>>
{
    fn advance(&mut self, model: &mut FrameState) -> Option<FrameAction> {
        for (cursor, step) in self.cursor.steps.by_ref() {
            match step.action {
                BindingAction::BeginPhase => {
                    let parent = if cursor == 0 {
                        None
                    } else {
                        let task = self.cursor.phases.next()?;

                        let found = model.phase_frames.get(&task.parent).copied()?;
                        self.cursor.phase = Some(task.kind);
                        Some(found)
                    };
                    self.cursor.frame = Some(self.cursor.frames.open(&mut model.frames, parent));
                }
                BindingAction::EndPhase => {
                    if !model.branches.is_empty() {
                        return None;
                    }
                    if let Some(finished) = self.cursor.frame.take() {
                        let _: Option<FrameCode> =
                            model.phase_frames.insert(step.occurrence, finished);
                    }
                }
                BindingAction::BeginAlternatives => {
                    let current = self.cursor.frame?;
                    model.branches.push(OpenBranch {
                        target: current,
                        arms: Count::from(model.arms.len()),
                    });
                    self.cursor.frame =
                        Some(self.cursor.frames.open(&mut model.frames, Some(current)));
                }
                BindingAction::NextAlternative => {
                    let (Some(branch), Some(arm)) =
                        (model.branches.last().copied(), self.cursor.frame)
                    else {
                        return None;
                    };
                    model.arms.push(arm);
                    self.cursor.frame = Some(
                        self.cursor
                            .frames
                            .open(&mut model.frames, Some(branch.target)),
                    );
                }
                BindingAction::EndAlternatives => {
                    let (Some(branch), Some(arm)) = (model.branches.pop(), self.cursor.frame)
                    else {
                        return None;
                    };
                    model.arms.push(arm);
                    self.cursor.frames.join(
                        &mut model.frames,
                        branch.target,
                        model.arms.get(usize::from(branch.arms)..)?,
                    );
                    model.arms.truncate(usize::from(branch.arms));
                    self.cursor.frame = Some(branch.target);
                }
                BindingAction::Read
                | BindingAction::Bind
                | BindingAction::Annotation
                | BindingAction::Delete
                | BindingAction::Cleanup
                | BindingAction::Global
                | BindingAction::Nonlocal => {
                    let current = self.cursor.frame?;
                    let ordinal = Integer::from(i64::try_from(cursor).unwrap_or(i64::MAX));
                    return Some(FrameAction::Name {
                        frame: current,
                        step: *step,
                        ordinal,
                        phase: self.cursor.phase,
                    });
                }
            }
        }

        Some(FrameAction::Complete)
    }
}

impl<F, I: Instruments> Drop for FrameCursor<'_, F, I> {
    fn drop(&mut self) {
        if let Some(mark) = self.mark.take() {
            self.instruments.leave(mark, &[]);
        }
    }
}

impl<I: Instruments> FrameLookupServicePort for ModelFramesService<I> {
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
}
