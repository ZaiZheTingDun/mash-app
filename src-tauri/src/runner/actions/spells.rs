//! A Command Spell decision and target are consumptive. Preserve the step
//! before sending input so reconnecting can never replay a decision.
use super::*;
use crate::screen::SpellDialog;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    Menu,
    Decision,
    Target,
    Recovery,
}

impl Step {
    fn description(self) -> &'static str {
        match self {
            Self::Menu => "令咒菜单或行动尚未确认",
            Self::Decision => "令咒确认内容或决定按钮尚未确认",
            Self::Target => "已发送决定，令咒选人尚未确认，消费结果未明",
            Self::Recovery => "已发送目标，令咒结果未明，尚未确认战斗恢复",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct SpellKey {
    pub(super) turn: String,
    pub(super) index: usize,
    pub(super) id: String,
    pub(super) option: usize,
    pub(super) target: Option<String>,
}

struct Pending {
    key: SpellKey,
    step: Step,
    sent: Instant,
    skipped: bool,
}

#[derive(Default)]
pub(in crate::runner) struct SpellProgress {
    pending: Option<Pending>,
    completed: Vec<SpellKey>,
}

impl SpellProgress {
    pub(super) fn resume_index(&self, turn: &BattleTurn) -> Option<usize> {
        if let Some(pending) = &self.pending {
            let key = &pending.key;
            let Action::CommandSpell {
                id, spell, target, ..
            } = turn.preparation_actions.get(key.index)?
            else {
                return None;
            };
            return (key.turn == turn.id
                && *id == key.id
                && command_spell_index(spell.as_deref()) == Some(key.option)
                && *target == key.target)
                .then_some(key.index);
        }
        Some(
            self.completed
                .iter()
                .rev()
                .find(|k| k.turn == turn.id)
                .map_or(0, |k| k.index + 1),
        )
    }

    pub(in crate::runner) fn submitted(&mut self) {
        self.completed.clear();
    }
}

impl<D: SkillDevice> SkillExecutor<'_, D> {
    fn send_spell_step(
        &mut self,
        key: &SpellKey,
        point: Point,
        step: Step,
    ) -> AutomationResult<bool> {
        if self.io.is_cancelled() {
            return Ok(false);
        }
        let sent = self.io.now();
        self.io.spells().pending = Some(Pending {
            key: key.clone(),
            step,
            sent,
            skipped: false,
        });
        self.tap_skill_step(point)
    }

    pub(super) fn execute_spell(
        &mut self,
        key: SpellKey,
        label: &str,
        option: usize,
        target: Point,
    ) -> AutomationResult<bool> {
        if self.io.spells().pending.is_none()
            && !self.send_spell_step(&key, COMMAND_SPELL_BUTTON, Step::Menu)?
        {
            return Ok(self.fail_skill_execution(label, "打开令咒菜单未确认"));
        }
        let mut query = self.skill_frame_request(
            &[
                COMMAND_SPELL_CLOSE_BUTTON_ELEMENT,
                BATTLE_ACTION_MENU_ELEMENT,
                ATTACK_BUTTON_ELEMENT,
            ],
            false,
            None,
        );
        query["commandSpell"] = serde_json::json!(true);
        let expected = if option == 0 {
            SpellDialog::NpRelease
        } else {
            SpellDialog::Restore
        };
        let mut last = None;
        while !self.io.is_cancelled() {
            let Some(pending) = self.io.spells().pending.as_ref() else {
                return Ok(false);
            };
            let (step, sent, skipped) = (pending.step, pending.sent, pending.skipped);
            let frame = self.read_skill_frame(query.clone())?;
            if self.io.is_cancelled() {
                return Ok(false);
            }
            let elapsed = self.io.now().duration_since(sent);
            if elapsed >= SKILL_WAIT_TIMEOUT {
                return Ok(self.fail_skill_execution(
                    label,
                    &format!("{}，上次观察 {last:?}，未重发", step.description()),
                ));
            }
            if let Some(frame) = frame {
                let picker = frame.visible(COMMAND_SPELL_CLOSE_BUTTON_ELEMENT);
                let Some(dialog) = frame.command_spell.as_ref() else {
                    self.io.sleep(SKILL_POLL_INTERVAL);
                    continue;
                };
                last = Some(dialog.state);
                self.emit_local_debug(
                    "Battle",
                    &format!(
                        "令咒 step={step:?} observed={dialog:?} frame={:?} elapsedMs={}",
                        frame.frame,
                        elapsed.as_millis()
                    ),
                );
                let next = match (step, dialog.state) {
                    (Step::Menu, SpellDialog::Menu)
                        if dialog.menu_enabled[option] == Some(true) =>
                    {
                        Some((COMMAND_SPELL_OPTIONS[option], Step::Decision))
                    }
                    (Step::Decision, SpellDialog::NpRelease | SpellDialog::Restore)
                        if dialog.state != expected =>
                    {
                        return Ok(
                            self.fail_skill_execution(label, "令咒确认内容与配置不符，未点击决定")
                        )
                    }
                    (Step::Decision, state)
                        if state == expected && dialog.enabled == Some(true) =>
                    {
                        Some((COMMAND_SPELL_CONFIRM, Step::Target))
                    }
                    (Step::Target, SpellDialog::Target) if picker == Some(true) => {
                        Some((target, Step::Recovery))
                    }
                    (Step::Recovery, SpellDialog::Unknown)
                        if picker == Some(false)
                            && frame.visible(BATTLE_DIALOG_CLOSE_ELEMENT) == Some(false) =>
                    {
                        if frame.battle_ready() {
                            let progress = self.io.spells();
                            progress.pending = None;
                            progress.completed.push(key);
                            return Ok(true);
                        }
                        if !skipped && frame.visible(BATTLE_ACTION_MENU_ELEMENT) == Some(false) {
                            if let Some(pending) = self.io.spells().pending.as_mut() {
                                pending.skipped = true;
                            }
                            self.tap_skip_animation_button("令咒后跳过动画");
                        }
                        None
                    }
                    _ => None,
                };
                if let Some((point, step)) = next {
                    if !self.send_spell_step(&key, point, step)? {
                        return Ok(self.fail_skill_execution(label, step.description()));
                    }
                    last = None;
                    continue;
                }
            }
            self.io.sleep(SKILL_POLL_INTERVAL);
        }
        Ok(false)
    }
}
