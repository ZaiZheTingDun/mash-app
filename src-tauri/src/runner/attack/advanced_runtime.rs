//! Advanced-mode attack rule execution and fallback handling.

use super::*;
use crate::screen::AttackObservation;

type Frontline = ([Option<u32>; 3], [bool; 3]);
type AttackFrame = (Vec<CommandCardMatch>, Vec<NoblePhantasmMatch>);

trait FollowupIo {
    fn perform_actions(&mut self, turn: &BattleTurn) -> AutomationResult<bool>;
    fn open_attack(&mut self, message: &str) -> AutomationResult<bool>;
    fn read_hand(&mut self, party: &[Option<u32>; 3]) -> AutomationResult<Option<AttackFrame>>;
    fn submit(
        &mut self,
        picks: &[Pick],
        cards: &[CommandCardMatch],
        party: &[Option<u32>; 3],
    ) -> AutomationResult<()>;
    fn skipped(&self, skip: SkippedCode);
    #[cfg(dev)]
    fn decision_span(&self) -> tracing::Span;
}

impl FollowupIo for Runner {
    fn perform_actions(&mut self, turn: &BattleTurn) -> AutomationResult<bool> {
        self.execute_turn_skills(turn)
    }
    fn open_attack(&mut self, message: &str) -> AutomationResult<bool> {
        self.emit("Battle", message);
        self.transition_battle_flow(BattleFlowEvent::BattleActionable);
        if !self.tap_attack_button()? {
            return Ok(false);
        }
        self.ensure_battle_speed_level_two()
    }
    fn read_hand(&mut self, party: &[Option<u32>; 3]) -> AutomationResult<Option<AttackFrame>> {
        self.read_attack_state(party)
    }
    fn submit(
        &mut self,
        picks: &[Pick],
        cards: &[CommandCardMatch],
        party: &[Option<u32>; 3],
    ) -> AutomationResult<()> {
        self.tap_picks("Attack", picks, cards, party)
    }
    fn skipped(&self, skip: SkippedCode) {
        self.emit_skipped_code(skip)
    }
    #[cfg(dev)]
    fn decision_span(&self) -> tracing::Span {
        battle_span!(self, "battle.card_decision")
    }
}

pub(super) struct AdvancedPlan {
    pub scene: Option<AdvancedBattleScene>,
    pub strategy: Option<GrandCardStrategy>,
    pub preferences: AttackPreferences,
}

#[derive(Debug, PartialEq, Eq)]
enum GrandPreparation {
    Startup,
    Control,
    None,
}

fn grand_preparation(
    hand: &AttackObservation,
    scene: &AdvancedBattleScene,
    progress: &GrandSceneProgress,
) -> GrandPreparation {
    // Returning would discard the player's picks. A partial hand is not
    // evidence that any configured skill or auto-swap has already run.
    if !hand.badges.is_empty() {
        GrandPreparation::None
    } else if !progress.started() {
        GrandPreparation::Startup
    } else if progress.controls < scene.control_actions.len() {
        GrandPreparation::Control
    } else {
        GrandPreparation::None
    }
}

struct GrandFollowup<'a> {
    scene: &'a AdvancedBattleScene,
    strategy: &'a GrandCardStrategy,
    servants: &'a [GrandServantRuntimeConfig],
    class: GrandClass,
    prefer_crit: bool,
    code_mode: CommandCodeMode,
    allow_np: bool,
}

impl GrandFollowup<'_> {
    fn choose(
        &self,
        cards: &[CommandCardMatch],
        nps: &[NoblePhantasmMatch],
        party: &[Option<u32>; 3],
        supports: &[bool; 3],
        skipped: &mut impl FnMut(SkippedCode),
    ) -> Vec<Pick> {
        choose_advanced_auto_picks_with_crit(
            self.scene,
            cards,
            if self.allow_np { nps } else { &[] },
            party,
            supports,
            self.servants,
            self.strategy,
            self.class,
            self.prefer_crit,
            self.code_mode,
            skipped,
        )
    }

    /// Play this hand without consuming startup, control, or Turn 1 actions.
    fn play_before_start<R: FollowupIo>(
        &self,
        runner: &mut R,
        cards: &[CommandCardMatch],
        party: &[Option<u32>; 3],
        supports: &[bool; 3],
    ) -> AutomationResult<()> {
        let picks = {
            #[cfg(dev)]
            let _span = runner.decision_span().entered();
            self.choose(cards, &[], party, supports, &mut |skip| {
                runner.skipped(skip)
            })
        };
        runner.submit(&picks, cards, party)
    }

    fn play<R: FollowupIo>(
        &self,
        runner: &mut R,
        turn: &BattleTurn,
        message: &str,
        lineup_after_actions: impl FnOnce(&mut R) -> Frontline,
    ) -> AutomationResult<()> {
        if !runner.perform_actions(turn)? {
            return Ok(());
        }
        let (party, supports) = lineup_after_actions(runner);
        if !runner.open_attack(message)? {
            return Ok(());
        }
        let Some((cards, nps)) = runner.read_hand(&party)? else {
            return Ok(());
        };
        let picks = {
            #[cfg(dev)]
            let _span = runner.decision_span().entered();
            self.choose(&cards, &nps, &party, &supports, &mut |skip| {
                runner.skipped(skip)
            })
        };
        runner.submit(&picks, &cards, &party)
    }
}

pub(super) fn grand_preparation_turn(id: String, preparation_actions: Vec<Action>) -> BattleTurn {
    BattleTurn {
        id,
        preparation_actions,
        servant_actions: Vec::new(),
        equipment_actions: Vec::new(),
        command_spell_actions: Vec::new(),
        enemy_target: None,
        attack_priority: Vec::new(),
        attack_mode: AttackMode::Normal,
        critical_strategy: CriticalAttackStrategy::default(),
        advanced_card_strategy: AdvancedCardStrategy::default(),
    }
}

pub(super) enum StartupRoute<'a> {
    BeforeAttack,
    AutoOrder(Option<&'a Action>),
    Matched,
}

struct GrandStartup {
    turn: BattleTurn,
    frontline: Frontline,
    progress: GrandSceneProgress,
}

impl GrandStartup {
    fn prepare(
        scene: &AdvancedBattleScene,
        controls: usize,
        original: &[Option<PartyMemberRuntime>; 6],
        route: StartupRoute<'_>,
        mut emit: impl FnMut(&str, &str, Option<ActionLogMeta>),
    ) -> Self {
        let mut members = original.clone();
        let mut actions = Vec::new();
        let automatic = matches!(route, StartupRoute::AutoOrder(_));
        let mut auto_order_change = None;
        match route {
            StartupRoute::AutoOrder(Some(action)) => {
                emit("Attack", "启动条件：自动将后排冠位从者换至前排", None);
                if action_frontline_available(&party_member_ids(&members), action) {
                    apply_party_member_lineup_change(&mut members, action);
                    actions.push(action.clone());
                    auto_order_change = Some(action.clone());
                } else {
                    emit("Battle", "跳过自动换位：目标不在可交换位置", None);
                }
            }
            StartupRoute::AutoOrder(None) => {
                emit(
                    "Attack",
                    "启动条件：主冠位不需要或无法自动换位，直接执行 Turn 1 技能",
                    None,
                );
            }
            StartupRoute::BeforeAttack | StartupRoute::Matched => {
                for action in scene.control_actions.iter().take(controls) {
                    if let Some(resolved) =
                        resolve_available_member_action(&members, original, action)
                    {
                        apply_party_member_lineup_change(&mut members, &resolved);
                    }
                }
            }
        }
        let control = scene.control_actions.get(controls);
        let next = controls + usize::from(control.is_some());
        match (&route, control) {
            (StartupRoute::BeforeAttack, Some(_)) => emit(
                "Battle",
                &format!("无启动条件，执行本回合控制行动 {next}"),
                None,
            ),
            (StartupRoute::BeforeAttack, None) => {
                emit("Battle", "无启动条件，直接执行 Turn 1 技能", None)
            }
            (_, Some(_)) => emit("Attack", &format!("Turn 1 执行本回合控制行动 {next}"), None),
            (_, None) => {}
        }
        let first = advanced_turn_actions(scene, 0).unwrap_or_default();
        for action in control.into_iter().chain(first) {
            // The automatic swap path requires known IDs for both positions.
            // Other paths also allow an unpinned support to swap.
            let resolved = if automatic {
                let Some(resolved) =
                    resolve_action_to_current_member_positions(&members, original, action)
                else {
                    emit(
                        "Battle",
                        "跳过行动：目标不在当前可用位置",
                        Some(skipped_action_log_meta(action)),
                    );
                    continue;
                };
                action_frontline_available(&party_member_ids(&members), &resolved)
                    .then_some(resolved)
            } else {
                resolve_available_member_action(&members, original, action)
            };
            let Some(resolved) = resolved else {
                emit(
                    "Battle",
                    "跳过行动：目标不在前排",
                    Some(skipped_action_log_meta(action)),
                );
                continue;
            };
            apply_party_member_lineup_change(&mut members, &resolved);
            actions.push(resolved);
        }
        Self {
            turn: grand_preparation_turn(scene.id.clone(), actions),
            frontline: frontline_party_ids_and_supports(&frontline_party_members(&members)),
            progress: GrandSceneProgress {
                controls: next,
                startup_controls: Some(next),
                prepared_turns: 1,
                auto_order_change,
            },
        }
    }
}

impl Runner {
    pub(super) fn prepare_grand_startup(
        &mut self,
        scene: &AdvancedBattleScene,
        route: StartupRoute<'_>,
    ) -> (BattleTurn, Frontline) {
        let plan = GrandStartup::prepare(
            scene,
            self.battle.grand_progress().controls,
            &self.build_full_party_members(),
            route,
            |screen, message, meta| match meta {
                Some(meta) => self.emit_action(message, meta),
                None => self.emit(screen, message),
            },
        );
        // On startup, mark Turn 1 prepared before leaving the current screen.
        *self.battle.grand_progress_mut() = plan.progress;
        (plan.turn, plan.frontline)
    }

    pub(super) fn handle_advanced_attack(
        &mut self,
        plan: AdvancedPlan,
        dealt: &AttackObservation,
        cards: Vec<CommandCardMatch>,
        nps: Vec<NoblePhantasmMatch>,
        party_ids: [Option<u32>; 3],
        party_supports: [bool; 3],
    ) -> AutomationResult<()> {
        let grand_servants = self.grand_servant_runtime_configs();
        let class = self.config.grand_class;
        let AttackPreferences {
            prefer_crit,
            code_mode,
        } = plan.preferences;
        let Some(scene) = plan.scene else {
            if !grand_servants.is_empty() {
                self.emit("Attack", "无高级指令配置，按冠位自动策略攻击");
                let scene = AdvancedBattleScene {
                    id: "__grand_auto_default__".into(),
                    enemy_target: None,
                    main_output: None,
                    grand_auto_order_change: None,
                    command_conditions: Vec::new(),
                    control_actions: Vec::new(),
                    turns: Vec::new(),
                    startup_actions: Vec::new(),
                    rules: Vec::new(),
                };
                let picks = battle_step!(
                    self,
                    "battle.card_decision",
                    GrandFollowup {
                        scene: &scene,
                        strategy: plan
                            .strategy
                            .as_ref()
                            .unwrap_or(&self.config.grand_card_strategy),
                        servants: &grand_servants,
                        class,
                        prefer_crit,
                        code_mode,
                        allow_np: true,
                    }
                    .choose(
                        &cards,
                        &nps,
                        &party_ids,
                        &party_supports,
                        &mut |skip| self.emit_skipped_code(skip)
                    )
                );
                self.tap_picks("Attack", &picks, &cards, &party_ids)?;
                return Ok(());
            }
            self.emit("Attack", "无高级指令配置，按默认顺序补位");
            self.pick_and_tap_attack_cards(&cards, &nps, &party_ids, &party_supports, None)?;
            return Ok(());
        };

        if let Some(strategy) = plan.strategy.as_ref() {
            let followup = |allow_np| GrandFollowup {
                scene: &scene,
                strategy,
                servants: &grand_servants,
                class,
                prefer_crit,
                code_mode,
                allow_np,
            };
            let progress = self.battle.grand_progress();
            let executed_control_count = progress.controls;
            let preparation = grand_preparation(dealt, &scene, progress);
            if preparation == GrandPreparation::Startup {
                let automatic = scene.grand_auto_order_change == Some(true);
                if !automatic
                    && !advanced_startup_conditions_match(
                        &scene,
                        &cards,
                        &party_ids,
                        &party_supports,
                    )
                {
                    let control_index = executed_control_count;
                    if let Some(control_action) = scene.control_actions.get(control_index).cloned()
                    {
                        self.emit(
                            "Attack",
                            &format!("启动条件未满足，执行控制行动 {}", control_index + 1),
                        );
                        if !self.return_from_attack_if_editable()? {
                            return Ok(());
                        }
                        thread::sleep(ACTION_DELAY);
                        if !self.wait_for_attack_button("Battle", SKILL_WAIT_TIMEOUT)? {
                            self.fail_action(
                                "Battle",
                                "返回 Battle 执行控制行动",
                                "等待攻击按钮超时".into(),
                            );
                            return Ok(());
                        }
                        let control_turn = grand_preparation_turn(
                            format!("{}_control_{}", scene.id, control_index + 1),
                            vec![control_action],
                        );
                        return followup(false).play(
                            self,
                            &control_turn,
                            "控制行动完成，返回指令卡攻击",
                            |runner| {
                                // Pre-start controls count only after perform_actions succeeds.
                                runner.battle.grand_progress_mut().controls = control_index + 1;
                                runner.advanced_current_frontline(&scene)
                            },
                        );
                    }

                    self.emit("Attack", "启动条件未满足，按自动优先级攻击且不释放宝具");
                    return followup(false).play_before_start(
                        self,
                        &cards,
                        &party_ids,
                        &party_supports,
                    );
                }

                let swap = if automatic {
                    match grand_auto_order_change_action(
                        &cards,
                        &party_ids,
                        &party_supports,
                        &grand_servants,
                        self.config.grand_class,
                    ) {
                        Ok(action) => action,
                        Err(AmbiguousCardCounts) => {
                            self.emit_warn(
                                "Attack",
                                "指令卡归属不完整，无法确定换位对象，本回合只出普通卡，下回合重新判断",
                            );
                            return followup(false).play_before_start(
                                self,
                                &cards,
                                &party_ids,
                                &party_supports,
                            );
                        }
                    }
                } else {
                    None
                };
                let route = if automatic {
                    StartupRoute::AutoOrder(swap.as_ref())
                } else {
                    self.emit("Attack", "启动条件满足，执行 Turn 1 技能");
                    StartupRoute::Matched
                };
                let (prep_turn, (startup_party_ids, startup_party_supports)) =
                    self.prepare_grand_startup(&scene, route);
                if !prep_turn.preparation_actions.is_empty() {
                    if !self.return_from_attack_if_editable()? {
                        return Ok(());
                    }
                    thread::sleep(ACTION_DELAY);
                    if !self.wait_for_attack_button("Battle", SKILL_WAIT_TIMEOUT)? {
                        self.fail_action(
                            "Battle",
                            "返回 Battle 执行启动行动",
                            "等待攻击按钮超时".into(),
                        );
                        return Ok(());
                    }
                    return followup(true).play(
                        self,
                        &prep_turn,
                        "Turn 1 技能完成，进入自动战斗",
                        |_| (startup_party_ids, startup_party_supports),
                    );
                }

                let picks = battle_step!(
                    self,
                    "battle.card_decision",
                    followup(true).choose(
                        &cards,
                        &nps,
                        &startup_party_ids,
                        &startup_party_supports,
                        &mut |skip| self.emit_skipped_code(skip)
                    )
                );
                self.tap_picks("Attack", &picks, &cards, &startup_party_ids)?;
                return Ok(());
            }

            if preparation == GrandPreparation::Control {
                let active_actions = progress.active_actions(&scene);
                let (control_actions, control_party_members) = self
                    .advanced_actions_and_members_after(
                        active_actions.into_iter(),
                        scene
                            .control_actions
                            .iter()
                            .skip(executed_control_count)
                            .take(1)
                            .cloned(),
                    );
                let (control_party_ids, control_party_supports) =
                    frontline_party_ids_and_supports(&control_party_members);
                let next_control_count = executed_control_count + 1;
                // Post-start controls advance even if all their targets are unavailable.
                self.battle.grand_progress_mut().controls = next_control_count;

                if !control_actions.is_empty() {
                    self.emit(
                        "Attack",
                        &format!("自动战斗执行本回合控制行动 {next_control_count}"),
                    );
                    if !self.return_from_attack_if_editable()? {
                        return Ok(());
                    }
                    thread::sleep(ACTION_DELAY);
                    if !self.wait_for_attack_button("Battle", SKILL_WAIT_TIMEOUT)? {
                        self.fail_action(
                            "Battle",
                            "返回 Battle 执行控制行动",
                            "等待攻击按钮超时".into(),
                        );
                        return Ok(());
                    }
                    let control_turn = grand_preparation_turn(
                        format!("{}_auto_control_{}", scene.id, next_control_count),
                        control_actions,
                    );
                    return followup(true).play(
                        self,
                        &control_turn,
                        "控制行动完成，返回指令卡攻击",
                        |_| (control_party_ids, control_party_supports),
                    );
                }

                let picks = battle_step!(
                    self,
                    "battle.card_decision",
                    followup(true).choose(
                        &cards,
                        &nps,
                        &control_party_ids,
                        &control_party_supports,
                        &mut |skip| self.emit_skipped_code(skip)
                    )
                );
                self.tap_picks("Attack", &picks, &cards, &control_party_ids)?;
                return Ok(());
            }
            if !dealt.badges.is_empty() {
                self.emit("Attack", "保留已选卡，跳过本手准备行动并补足剩余卡位");
            }
            let allow_np = progress.started();
            let picks = battle_step!(
                self,
                "battle.card_decision",
                followup(allow_np)
                    .choose(&cards, &nps, &party_ids, &party_supports, &mut |skip| self
                        .emit_skipped_code(skip))
            );
            self.tap_picks("Attack", &picks, &cards, &party_ids)?;
            return Ok(());
        }

        let mut cards = cards;
        let mut nps = nps;
        let mut next_rule_index = 0usize;
        let mut guard = 0usize;
        while next_rule_index < scene.rules.len() && guard <= scene.rules.len() {
            guard += 1;
            let Some((rule_index, rule)) = scene
                .rules
                .iter()
                .enumerate()
                .skip(next_rule_index)
                .find(|(_, rule)| {
                    advanced_rule_matches(rule, &cards, &nps, &party_ids, &party_supports)
                })
                .map(|(index, rule)| (index, rule.clone()))
            else {
                break;
            };

            let prep_actions: Vec<Action> = rule
                .actions
                .iter()
                .filter_map(|action| action.as_preparation_action())
                .collect();
            let attack_priority: Vec<AttackCard> = rule
                .actions
                .iter()
                .filter_map(|action| action.as_attack_card())
                .collect();

            if !prep_actions.is_empty() {
                self.emit(
                    "Attack",
                    &format!("高级规则 {} 命中，返回执行准备行动", rule_index + 1),
                );
                if !self.return_from_attack_if_editable()? {
                    return Ok(());
                }
                thread::sleep(ACTION_DELAY);
                if !self.wait_for_attack_button("Battle", SKILL_WAIT_TIMEOUT)? {
                    self.fail_action(
                        "Battle",
                        "返回 Battle 执行高级规则准备行动",
                        "等待攻击按钮超时".into(),
                    );
                    return Ok(());
                }
                let prep_turn = BattleTurn {
                    id: rule.id.clone(),
                    preparation_actions: prep_actions,
                    servant_actions: Vec::new(),
                    equipment_actions: Vec::new(),
                    command_spell_actions: Vec::new(),
                    enemy_target: None,
                    attack_priority: Vec::new(),
                    attack_mode: AttackMode::Normal,
                    critical_strategy: CriticalAttackStrategy::default(),
                    advanced_card_strategy: AdvancedCardStrategy::default(),
                };
                if !self.execute_turn_skills(&prep_turn)? {
                    return Ok(());
                }

                self.emit("Battle", "高级规则准备行动完成，重新进入指令卡");
                self.transition_battle_flow(BattleFlowEvent::BattleActionable);
                if !self.tap_attack_button()? {
                    return Ok(());
                }
                if !self.ensure_battle_speed_level_two()? {
                    return Ok(());
                }
                let Some((next_cards, next_nps)) = self.read_attack_state(&party_ids)? else {
                    return Ok(());
                };
                cards = next_cards;
                nps = next_nps;
                if !attack_priority.is_empty() {
                    self.emit(
                        "Attack",
                        &format!("高级规则 {} 准备后执行攻击", rule_index + 1),
                    );
                    self.pick_and_tap_attack_cards(
                        &cards,
                        &nps,
                        &party_ids,
                        &party_supports,
                        Some(&attack_priority),
                    )?;
                    return Ok(());
                }
                next_rule_index = rule_index + 1;
                continue;
            }

            if !attack_priority.is_empty() {
                self.emit(
                    "Attack",
                    &format!("高级规则 {} 命中，执行攻击", rule_index + 1),
                );
                self.pick_and_tap_attack_cards(
                    &cards,
                    &nps,
                    &party_ids,
                    &party_supports,
                    Some(&attack_priority),
                )?;
                return Ok(());
            }

            next_rule_index = rule_index + 1;
        }

        self.emit("Attack", "无高级规则命中攻击，按默认顺序补位");
        self.pick_and_tap_attack_cards(&cards, &nps, &party_ids, &party_supports, None)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
