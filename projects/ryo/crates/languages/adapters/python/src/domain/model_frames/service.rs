//! The `frames` service of the model: free functions named by verb over the sparse environments of the flow's interpretation,
//! with no IO and no ports. A frame holds only the names it wrote over the frame it was opened from; the arms of alternatives
//! are joined as sets.

use super::interface::ModelFrames;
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
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelFramesService;

impl ModelFrames for ModelFramesService {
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
                ModelFramesService.wildcard(model, target, *scope);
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
                if let Some(found) = ModelFramesService.lookup(model, arm, *key) {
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
