//! Resolve one attack from the current scene and prepared turn. Rebuild on
//! each new hand so that a turn change never reuses prior template requests.
use super::*;

pub(super) enum AttackRules<'a> {
    Normal(Option<&'a BattleTurn>),
    Advanced {
        scene: Option<&'a AdvancedBattleScene>,
        // Legacy action rules have no Grand strategy or code templates.
        strategy: Option<&'a GrandCardStrategy>,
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
        let rules = if let Some(scenes) = advanced {
            let scene = scenes.get(index);
            let strategy = match scene {
                Some(scene) if !scene.rules.is_empty() && !uses_advanced_strategy_flow(scene) => {
                    None
                }
                Some(scene) => Some(grand_card_strategy_for_attack(
                    scene,
                    battle.grand_progress().prepared_turns,
                    &config.grand_card_strategy,
                )),
                None => Some(&config.grand_card_strategy),
            };
            AttackRules::Advanced { scene, strategy }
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
        }
    }

    pub(super) fn requires_np(&self) -> bool {
        match self.rules {
            AttackRules::Normal(turn) => turn.is_some_and(battle_turn_requires_np_recognition),
            AttackRules::Advanced { scene: None, .. } => self.has_grand_servants,
            AttackRules::Advanced {
                scene: Some(scene),
                strategy: None,
            } => scene
                .rules
                .iter()
                .any(advanced_rule_requires_np_recognition),
            AttackRules::Advanced {
                scene: Some(scene),
                strategy: Some(strategy),
            } => advanced_scene_requires_np_recognition(scene, self.has_grand_servants, strategy),
        }
    }

    pub(super) fn recognition(&self) -> AttackRead {
        let prefer = self.preferences.prefer_crit;
        let (mode, mut ids, recognize_command_cards, advanced_needs_crit) = match self.rules {
            AttackRules::Normal(turn) => (
                turn.map(|turn| turn.attack_mode).unwrap_or_default(),
                turn.map(turn_command_code_ids).unwrap_or_default(),
                prefer || normal_scenes_need_command_card_recognition(self.normal_scenes),
                turn.is_some_and(|turn| turn.attack_mode == AttackMode::Advanced),
            ),
            AttackRules::Advanced {
                scene, strategy, ..
            } => (
                AttackMode::Advanced,
                strategy
                    .map(|s| rule_command_code_ids(&s.custom_rules))
                    .unwrap_or_default(),
                true,
                // Reading the per-card crit digits costs ~15% of the
                // recognition call, so only request it when something actually
                // consumes the values: crit logging, crit-aware picking, or an
                // advanced command-card condition with a minimum crit chance.
                scene.is_some_and(advanced_scene_requires_crit_chance),
            ),
        };
        ids.sort_unstable();
        ids.dedup();
        let critical = mode == AttackMode::Critical;
        let recognize_critical_chance = should_log_command_card_crit_chances(prefer, critical);
        AttackRead {
            recognize_command_cards,
            tolerate_missing_owners: prefer || critical,
            recognize_critical_chance,
            include_critical_chance: recognize_critical_chance || advanced_needs_crit,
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
        if self.auto_takeover_for_current_state()
            || (self.advanced_mode && self.grand_takeover_for_current_attack())
        {
            return self
                .auto_battle
                .as_ref()
                .is_some_and(|strategy| strategy.noble_phantasm.mode != NoblePhantasmUseMode::Off);
        }
        self.attack_decision().requires_np()
    }
}
