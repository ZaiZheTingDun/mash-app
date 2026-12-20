//! Resolve one attack from the current scene and prepared turn. Rebuild on
//! each new hand so that a turn change never reuses prior template requests.
use super::*;

pub(in crate::runner) enum GrandAttack {
    Strategy(GrandCardStrategy),
    Normal(Vec<AttackCard>),
}

impl GrandAttack {
    pub(in crate::runner) fn resolve(
        scene: &AdvancedBattleScene,
        prepared_turns: usize,
        project: &GrandCardStrategy,
    ) -> Self {
        match grand_turn_for_attack(scene, prepared_turns) {
            Some(turn) if turn.attack_mode == crate::GrandAttackMode::Normal => {
                Self::Normal(turn.attack_priority.clone())
            }
            turn => Self::Strategy(
                turn.and_then(|t| t.grand_card_strategy.as_ref())
                    .unwrap_or(project)
                    .clone(),
            ),
        }
    }
}

pub(super) enum AttackRules<'a> {
    Normal(Option<&'a BattleTurn>),
    Advanced {
        scene: Option<&'a AdvancedBattleScene>,
        // Only legacy action rules bypass the Grand startup and control flow.
        attack: Option<GrandAttack>,
    },
}

#[derive(Clone, Copy)]
pub(super) struct AttackPreferences {
    pub prefer_crit: bool,
    pub code_mode: CommandCodeMode,
}

impl From<&RunConfig> for AttackPreferences {
    fn from(config: &RunConfig) -> Self {
        Self {
            prefer_crit: config.prefer_higher_critical_chance,
            code_mode: config.command_code_mode,
        }
    }
}

pub(super) struct AttackDecision<'a> {
    pub rules: AttackRules<'a>,
    pub preferences: AttackPreferences,
    has_grand_servants: bool,
    startup_requires_crit: bool,
    normal_scenes: &'a [BattleScene],
}

pub(super) struct AttackRead {
    pub recognize_command_cards: bool,
    pub tolerate_missing_owners: bool,
    pub recognize_critical_chance: bool,
    pub include_critical_chance: bool,
    pub recognize_noble_phantasms: bool,
    pub ids: Vec<u32>,
}

impl<'a> AttackDecision<'a> {
    pub(super) fn resolve(
        config: &'a RunConfig,
        battle: &BattleState,
        scenes: &'a [BattleScene],
        advanced: Option<&'a [AdvancedBattleScene]>,
    ) -> Self {
        let index = battle.current_scene_index;
        let mut startup_requires_crit = false;
        let rules = if let Some(scenes) = advanced {
            let scene = scenes.get(index);
            startup_requires_crit = scene.is_some_and(|scene| {
                !battle.grand_progress().started()
                    && scene.grand_auto_order_change != Some(true)
                    && conditions::active_startup_conditions(scene)
                        .any(|condition| condition.min_crit_chance.unwrap_or(0) > 0)
            });
            let attack = match scene {
                Some(scene) if !scene.rules.is_empty() && !uses_advanced_strategy_flow(scene) => {
                    None
                }
                Some(scene) => Some(GrandAttack::resolve(
                    scene,
                    battle.grand_progress().prepared_turns,
                    &config.grand_card_strategy,
                )),
                None => Some(GrandAttack::Strategy(config.grand_card_strategy.clone())),
            };
            AttackRules::Advanced { scene, attack }
        } else {
            AttackRules::Normal(normal_turn_for_current_scene(
                scenes,
                index,
                battle.current_turn_index,
            ))
        };
        Self {
            rules,
            preferences: AttackPreferences::from(config),
            normal_scenes: scenes,
            has_grand_servants: !config.grand_servants.is_empty(),
            startup_requires_crit,
        }
    }

    pub(super) fn requires_np(&self) -> bool {
        match self.rules {
            AttackRules::Normal(turn) => turn.is_some_and(battle_turn_requires_np_recognition),
            AttackRules::Advanced { scene: None, .. } => self.has_grand_servants,
            AttackRules::Advanced {
                scene: Some(scene),
                attack: None,
            } => scene
                .rules
                .iter()
                .any(advanced_rule_requires_np_recognition),
            AttackRules::Advanced {
                scene: Some(scene),
                attack: Some(GrandAttack::Strategy(ref strategy)),
            } => advanced_scene_requires_np_recognition(scene, self.has_grand_servants, strategy),
            AttackRules::Advanced {
                scene: Some(_),
                attack: Some(GrandAttack::Normal(ref priority)),
            } => priority
                .iter()
                .any(|entry| grand_priority_card_kind(entry) == Some("np")),
        }
    }

    pub(super) fn recognition(&self) -> AttackRead {
        let prefer = self.preferences.prefer_crit;
        let (mode, mut ids, recognize_command_cards) = match self.rules {
            AttackRules::Normal(turn) => (
                turn.map(|turn| turn.attack_mode).unwrap_or_default(),
                turn.map(turn_command_code_ids).unwrap_or_default(),
                prefer || normal_scenes_need_command_card_recognition(self.normal_scenes),
            ),
            // Opening conditions and automatic Order Change still inspect the
            // command hand even when a normal priority contains only NPs.
            AttackRules::Advanced { ref attack, .. } => match attack {
                Some(GrandAttack::Normal(priority)) => (
                    AttackMode::Normal,
                    priority
                        .iter()
                        .filter(|entry| {
                            grand_priority_card_kind(entry).is_some_and(|kind| kind != "np")
                        })
                        .filter_map(|entry| entry.command_code_id)
                        .collect(),
                    true,
                ),
                Some(GrandAttack::Strategy(strategy)) => (
                    AttackMode::Advanced,
                    rule_command_code_ids(&strategy.custom_rules),
                    true,
                ),
                None => (AttackMode::Advanced, Vec::new(), true),
            },
        };
        ids.sort_unstable();
        ids.dedup();
        let critical = mode == AttackMode::Critical;
        let recognize_critical_chance = should_log_command_card_crit_chances(prefer, critical);
        AttackRead {
            recognize_command_cards,
            tolerate_missing_owners: prefer || critical,
            recognize_critical_chance,
            include_critical_chance: recognize_critical_chance
                || mode == AttackMode::Advanced
                || self.startup_requires_crit,
            recognize_noble_phantasms: self.requires_np(),
            ids,
        }
    }
}

impl Runner {
    pub(super) fn attack_decision(&self) -> AttackDecision<'_> {
        AttackDecision::resolve(
            &self.config,
            &self.battle,
            &self.scenes,
            self.advanced_mode
                .then_some(self.advanced_scenes.as_slice()),
        )
    }

    pub(super) fn current_attack_requires_np_recognition(&self) -> bool {
        self.attack_decision().requires_np()
    }
}
