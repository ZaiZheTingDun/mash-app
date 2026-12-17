use super::*;

pub(crate) const SERVANT_SKILLS: [[Point; 3]; 3] = [
    [
        Point::new(0.058, 0.807),
        Point::new(0.127, 0.807),
        Point::new(0.196, 0.807),
    ],
    [
        Point::new(0.305, 0.807),
        Point::new(0.374, 0.807),
        Point::new(0.443, 0.807),
    ],
    [
        Point::new(0.553, 0.807),
        Point::new(0.622, 0.807),
        Point::new(0.691, 0.807),
    ],
];

pub(crate) const EQUIPMENT_BUTTON: Point = Point::new(0.933, 0.434);

/// Master / equipment skill buttons
pub(crate) const EQUIPMENT_SKILLS: [Point; 3] = [
    Point::new(0.708, 0.436),
    Point::new(0.777, 0.436),
    Point::new(0.848, 0.436),
];

/// Attack button position on the battle screen.
pub(crate) const ATTACK_BUTTON: Point = Point::new(0.887, 0.844);

/// Return button on the attack-card screen, used after advanced-mode card
/// inspection when the runner needs to go back to Battle and run skills.
pub(crate) const ATTACK_SCREEN_RETURN: Point = Point::new(0.938, 0.947);

/// Battle-speed button on the attack-card screen.
pub(crate) const ATTACK_SCREEN_SPEED_BUTTON: Point = Point::new(0.882, 0.075);

pub(crate) const ATTACK_SCREEN: &str = "Attack";
pub(crate) const ATTACK_SCREEN_SPEED_1_ELEMENT: &str = "battle_speed_1";
pub(crate) const ATTACK_SCREEN_SPEED_2_ELEMENT: &str = "battle_speed_2";
pub(crate) const CANNOT_USE_NP_CLOSE_BUTTON_ELEMENT: &str = "cannot_use_np_close_button";
pub(crate) const CANNOT_USE_NP_CLOSE_REGION: NormRect = NormRect {
    x: 0.771,
    y: 0.347,
    w: 0.011,
    h: 0.018,
};
pub(crate) const CANNOT_USE_NP_CLOSE_POINT: Point = Point::new(
    CANNOT_USE_NP_CLOSE_REGION.x + CANNOT_USE_NP_CLOSE_REGION.w / 2.0,
    CANNOT_USE_NP_CLOSE_REGION.y + CANNOT_USE_NP_CLOSE_REGION.h / 2.0,
);

/// Tap target that, when pressed during a skill / NP animation, makes the
/// game skip ahead to the next actionable frame. Same physical button
/// works after every skill on the battle screen.
pub(crate) const SKIP_ANIMATION_BUTTON: Point = Point::new(0.685, 0.095);
pub(crate) const SKILL_USE_DIALOG_TEMPLATE: &str = "battle/dialog_skill_use";
pub(crate) const SKILL_USE_DIALOG_THRESHOLD: f64 = 0.8;
pub(crate) const SKILL_USE_CONFIRM_LUMA_THRESHOLD: f64 = 210.0;
pub(crate) const SKILL_USE_DIALOG_REGION: NormRect = NormRect {
    x: 0.421,
    y: 0.211,
    w: 0.135,
    h: 0.08,
};
pub(crate) const SKILL_USE_CONFIRM_REGION: NormRect = NormRect {
    x: 0.566,
    y: 0.565,
    w: 0.039,
    h: 0.044,
};
pub(crate) const SKILL_USE_CONFIRM_POINT: Point = Point::new(
    SKILL_USE_CONFIRM_REGION.x + SKILL_USE_CONFIRM_REGION.w / 2.0,
    SKILL_USE_CONFIRM_REGION.y + SKILL_USE_CONFIRM_REGION.h / 2.0,
);

pub(crate) const BATTLE_SCREEN: &str = "Battle";
pub(crate) const SUPPORT_SELECT_SCREEN: &str = "SupportSelect";
pub(crate) const ATTACK_BUTTON_ELEMENT: &str = "attack_button";
pub(crate) const BATTLE_ACTION_MENU_ELEMENT: &str = "battle_action_menu";
pub(crate) const SKILL_TARGET_CLOSE_BUTTON_ELEMENT: &str = "skill_target_close_button";
pub(crate) const COMMAND_SPELL_CLOSE_BUTTON_ELEMENT: &str = "command_spell_close_button";
pub(crate) const ORDER_CHANGE_CLOSE_BUTTON_ELEMENT: &str = "order_change_close_button";
pub(crate) const SUPPORT_SCROLL_THUMB_START_ELEMENT: &str = "support_scroll_thumb_start";
pub(crate) const SUPPORT_SCROLL_THUMB_END_ELEMENT: &str = "support_scroll_thumb_end";
pub(crate) const SUPPORT_SCROLL_END_ELEMENT: &str = "support_scroll_end";
/// Party servant auto-placement is reserved for a later implementation.
/// Keep the config shape intact, but do not enter ServantSelect from
/// TeamConfirm yet.
pub(crate) const ENABLE_PARTY_SERVANT_AUTO_PLACEMENT: bool = false;

/// Region of the top-right `BATTLE m/n` HUD strip. The CV sidecar
/// anchors on the gold `BATTLE` label inside this region and reads
/// the `(m, n)` digit pair to its right; `m` drives which configured
/// `BattleScene` block runs this iteration.
pub(crate) const BATTLE_SCENE_REGION: NormRect = NormRect {
    x: 0.587,
    y: 0.000,
    w: 0.160,
    h: 0.062,
};

/// Skill-slot presence probe shared by the debug tool and the auto-battle
/// runner: scan only the strip that can hold each button's white top frame.
pub(crate) const SKILL_SLOT_SCAN_REGION: NormRect = NormRect {
    x: 0.0,
    y: 0.735,
    w: 0.76,
    h: 0.070,
};
pub(crate) const SKILL_SLOT_WHITE_LUMA: f64 = 185.0;
/// Measured real buttons score 1.00; empty slots 0.07–0.20.
pub(crate) const SKILL_SLOT_MIN_FRACTION: f64 = 0.95;

/// Top-right close button of the servant-status popup that opens when an
/// empty skill slot is tapped. Reuses the shared battle close template.
pub(crate) const AUTO_STATUS_CLOSE_REGION: NormRect = NormRect {
    x: 0.800,
    y: 0.055,
    w: 0.110,
    h: 0.120,
};
pub(crate) const AUTO_STATUS_CLOSE_THRESHOLD: f64 = 0.72;

/// Tight crop around the cooldown number at a skill button's bottom-right
/// corner. Values were calibrated on 1920×1080 frames: the OCR must see only
/// the digit, never the "剩余/残り" word to its left.
pub(crate) const SKILL_COOLDOWN_CORNER_DX: f64 = 0.012;
pub(crate) const SKILL_COOLDOWN_CORNER_DY: f64 = 0.009;
pub(crate) const SKILL_COOLDOWN_CORNER_WIDTH: f64 = 0.015;
pub(crate) const SKILL_COOLDOWN_CORNER_HEIGHT: f64 = 0.040;

/// Label strip left of the cooldown digit. Cooling skills show "剩余"/"残り"
/// here; ready skills do not, so it filters icon-art false positives.
pub(crate) const SKILL_COOLDOWN_LABEL_DX: f64 = -0.032;
pub(crate) const SKILL_COOLDOWN_LABEL_DY: f64 = 0.028;
pub(crate) const SKILL_COOLDOWN_LABEL_WIDTH: f64 = 0.032;
pub(crate) const SKILL_COOLDOWN_LABEL_HEIGHT: f64 = 0.036;

/// Ally target positions for skill targeting (servant_1, servant_2, servant_3)
pub(crate) const SKILL_TARGETS: [Point; 3] = [
    Point::new(0.254, 0.474),
    Point::new(0.499, 0.474),
    Point::new(0.744, 0.474),
];

pub(crate) const SELECT_ADD_INFO_CLOSE: NormRect = NormRect {
    x: 0.829,
    y: 0.196,
    w: 0.077,
    h: 0.106,
};
pub(crate) const SKILL_SELECTION_CLOSE_BUTTON_TEMPLATE: &str = "shared/battle/battle_close_button";
pub(crate) const SELECT_ADD_INFO_OPTIONS_2: [Point; 2] =
    [Point::new(0.498, 0.584), Point::new(0.749, 0.584)];
pub(crate) const SELECT_ADD_INFO_OPTIONS_3: [Point; 3] = [
    Point::new(0.414, 0.584),
    Point::new(0.592, 0.584),
    Point::new(0.780, 0.584),
];

pub(crate) const SELECT_TREASURE_DEVICE_CLOSE: NormRect = NormRect {
    x: 0.820,
    y: 0.141,
    w: 0.077,
    h: 0.099,
};
pub(crate) const COMMAND_TYPE_SELF_TREASURE_DEVICE_CLOSE: NormRect = NormRect {
    x: 0.820,
    y: 0.158,
    w: 0.076,
    h: 0.102,
};
pub(crate) const NP_SELECTION_OPTIONS_2: [Point; 2] =
    [Point::new(0.372, 0.522), Point::new(0.613, 0.522)];
pub(crate) const NP_SELECTION_OPTIONS_3: [Point; 3] = [
    Point::new(0.248, 0.522),
    Point::new(0.496, 0.522),
    Point::new(0.741, 0.522),
];

/// Enemy target positions for attack targeting (enemy_1..enemy_6).
/// Coordinates are normalized from 2560x1440 screenshots.
pub(crate) const ENEMY_TARGETS: [Point; 6] = [
    Point::new(0.11015625, 0.04583333333333333),
    Point::new(0.26640625, 0.04583333333333333),
    Point::new(0.42265625, 0.04583333333333333),
    Point::new(0.033203125, 0.18263888888888888),
    Point::new(0.189453125, 0.18263888888888888),
    Point::new(0.345703125, 0.18263888888888888),
];

/// Command card positions on the attack screen (5 cards left to right)
pub(crate) const COMMAND_CARDS: [Point; 5] = [
    Point::new(0.097, 0.678),
    Point::new(0.303, 0.678),
    Point::new(0.504, 0.678),
    Point::new(0.705, 0.678),
    Point::new(0.907, 0.678),
];

pub(crate) const NOBLE_PHANTASMS: [Point; 3] = [
    Point::new(0.319, 0.242),
    Point::new(0.497, 0.242),
    Point::new(0.680, 0.242),
];

/// Command Spell (令咒) entry button on the battle screen — opens the
/// modal listing the available spells.
pub(crate) const COMMAND_SPELL_BUTTON: Point = Point::new(0.829, 0.113);

/// Spell-option tap targets inside the Command Spell modal
/// (`CommandSpell_open.png`). Indices align with `command_spell_index`:
/// 0 = "宝具解放" (np_release), 1 = "灵基修复" (restore).
pub(crate) const COMMAND_SPELL_OPTIONS: [Point; 2] =
    [Point::new(0.500, 0.460), Point::new(0.500, 0.690)];

/// "决定" confirm button on the Command Spell confirmation dialog
/// (`command_spell_confirmation.png`). Its mirror "取消" button at
/// roughly (0.340, 0.600) is intentionally not exposed — the runner
/// always confirms.
pub(crate) const COMMAND_SPELL_CONFIRM: Point = Point::new(0.660, 0.600);

/// In-battle Order Change servant card tap positions, left to right on the
/// change screen. Front-line slots are indices 0-2, back-line slots are 3-5.
pub(crate) const ORDER_CHANGE_SLOTS: [Point; 6] = [
    Point::new(0.107, 0.486),
    Point::new(0.264, 0.486),
    Point::new(0.420, 0.486),
    Point::new(0.576, 0.486),
    Point::new(0.732, 0.486),
    Point::new(0.888, 0.486),
];

/// In-battle Order Change SELECT-marker detection centers from the user's
/// 2560x1440 reference capture. These are detection coordinates, not tap
/// positions.
pub(crate) const ORDER_CHANGE_SELECTION_POINTS: [Point; 6] = [
    Point::new(274.0 / 2560.0, 368.0 / 1440.0),
    Point::new(674.0 / 2560.0, 368.0 / 1440.0),
    Point::new(1074.0 / 2560.0, 368.0 / 1440.0),
    Point::new(1474.0 / 2560.0, 368.0 / 1440.0),
    Point::new(1874.0 / 2560.0, 368.0 / 1440.0),
    Point::new(2274.0 / 2560.0, 368.0 / 1440.0),
];

pub(crate) const ORDER_CHANGE_CONFIRM: Point = Point::new(0.500, 0.872);

/// Settle time between taps in the Command Spell dialog stack. Each tap
/// pops or pushes a full-screen modal (open dialog → confirmation →
/// target picker), so we wait noticeably longer than `ACTION_DELAY`
/// (which is sized for in-place taps on the battle screen).
pub(crate) const COMMAND_SPELL_DIALOG_SETTLE: Duration = Duration::from_millis(600);

pub(crate) const AP_RECOVERY_ITEMS_REGION: NormRect = NormRect {
    x: 0.244,
    y: 0.142,
    w: 0.095,
    h: 0.659,
};
pub(crate) const AP_RECOVERY_SCROLLBAR_BOTTOM: Point = Point::new(1520.0 / 1920.0, 820.0 / 1080.0);
// Center of the right-hand confirmation button, grouped by dialog height.
pub(crate) const AP_RECOVERY_CONFIRM_UPPER: Point = Point::new(0.66, 0.78);
pub(crate) const AP_RECOVERY_CONFIRM_LOWER: Point = Point::new(0.66, 0.81);
pub(crate) const AP_RECOVERY_LIST_LABEL_TEMPLATE: &str = "items/label_item";
pub(crate) const AP_RECOVERY_LIST_LABEL_NEW_TEMPLATE: &str = "items/label_item_new";
pub(crate) const AP_RECOVERY_LIST_LABEL_NEW_REFERENCE_WIDTH: f64 = 1920.0;
pub(crate) const AP_RECOVERY_ITEM_THRESHOLD: f64 = 0.82;

// ---------------------------------------------------------------------------
// Debug: expose coordinate constants for visualization
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LabeledPoint {
    pub label: String,
    pub point: Point,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LabeledRegion {
    pub label: String,
    pub region: NormRect,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CoordGroup {
    pub id: String,
    pub label: String,
    pub points: Vec<LabeledPoint>,
    pub regions: Vec<LabeledRegion>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct DebugCoordinates {
    pub groups: Vec<CoordGroup>,
}

/// Snapshot of every `Point` / `NormRect` constant the runner uses, grouped
/// for display in the debug UI.
pub(crate) fn debug_coordinates() -> DebugCoordinates {
    let mut servant_skill_points = Vec::with_capacity(9);
    for (si, row) in SERVANT_SKILLS.iter().enumerate() {
        for (ki, p) in row.iter().enumerate() {
            servant_skill_points.push(LabeledPoint {
                label: format!("S{}.{}", si + 1, ki + 1),
                point: *p,
            });
        }
    }

    let mut equipment_points = Vec::with_capacity(4);
    equipment_points.push(LabeledPoint {
        label: "Menu".into(),
        point: EQUIPMENT_BUTTON,
    });
    for (i, p) in EQUIPMENT_SKILLS.iter().enumerate() {
        equipment_points.push(LabeledPoint {
            label: format!("E{}", i + 1),
            point: *p,
        });
    }

    let groups = vec![
        CoordGroup {
            id: "servantSkills".into(),
            label: "从者技能".into(),
            points: servant_skill_points,
            regions: Vec::new(),
        },
        CoordGroup {
            id: "equipment".into(),
            label: "御主技能 / 装备".into(),
            points: equipment_points,
            regions: Vec::new(),
        },
        CoordGroup {
            id: "attack".into(),
            label: "攻击".into(),
            points: vec![LabeledPoint {
                label: "Attack".into(),
                point: ATTACK_BUTTON,
            }],
            regions: Vec::new(),
        },
        CoordGroup {
            id: "battleScene".into(),
            label: "战斗场景".into(),
            points: Vec::new(),
            regions: vec![LabeledRegion {
                label: "BattleSceneRegion".into(),
                region: BATTLE_SCENE_REGION,
            }],
        },
        CoordGroup {
            id: "skillTargets".into(),
            label: "技能目标".into(),
            points: SKILL_TARGETS
                .iter()
                .enumerate()
                .map(|(i, p)| LabeledPoint {
                    label: format!("Ally{}", i + 1),
                    point: *p,
                })
                .collect(),
            regions: Vec::new(),
        },
        CoordGroup {
            id: "skillSelections".into(),
            label: "技能二次选择".into(),
            points: vec![
                LabeledPoint {
                    label: "SelectAddInfo 2-1".into(),
                    point: SELECT_ADD_INFO_OPTIONS_2[0],
                },
                LabeledPoint {
                    label: "SelectAddInfo 2-2".into(),
                    point: SELECT_ADD_INFO_OPTIONS_2[1],
                },
                LabeledPoint {
                    label: "SelectAddInfo 3-1".into(),
                    point: SELECT_ADD_INFO_OPTIONS_3[0],
                },
                LabeledPoint {
                    label: "SelectAddInfo 3-2".into(),
                    point: SELECT_ADD_INFO_OPTIONS_3[1],
                },
                LabeledPoint {
                    label: "SelectAddInfo 3-3".into(),
                    point: SELECT_ADD_INFO_OPTIONS_3[2],
                },
                LabeledPoint {
                    label: "NP 2-1".into(),
                    point: NP_SELECTION_OPTIONS_2[0],
                },
                LabeledPoint {
                    label: "NP 2-2".into(),
                    point: NP_SELECTION_OPTIONS_2[1],
                },
                LabeledPoint {
                    label: "NP 3-1".into(),
                    point: NP_SELECTION_OPTIONS_3[0],
                },
                LabeledPoint {
                    label: "NP 3-2".into(),
                    point: NP_SELECTION_OPTIONS_3[1],
                },
                LabeledPoint {
                    label: "NP 3-3".into(),
                    point: NP_SELECTION_OPTIONS_3[2],
                },
            ],
            regions: vec![
                LabeledRegion {
                    label: "SelectAddInfo close".into(),
                    region: SELECT_ADD_INFO_CLOSE,
                },
                LabeledRegion {
                    label: "selectTreasureDeviceInfo close".into(),
                    region: SELECT_TREASURE_DEVICE_CLOSE,
                },
                LabeledRegion {
                    label: "commandTypeSelfTreasureDevice close".into(),
                    region: COMMAND_TYPE_SELF_TREASURE_DEVICE_CLOSE,
                },
            ],
        },
        CoordGroup {
            id: "enemyTargets".into(),
            label: "敌人目标".into(),
            points: ENEMY_TARGETS
                .iter()
                .enumerate()
                .map(|(i, p)| LabeledPoint {
                    label: format!("Enemy{}", i + 1),
                    point: *p,
                })
                .collect(),
            regions: Vec::new(),
        },
        CoordGroup {
            id: "commandCards".into(),
            label: "指令卡".into(),
            points: COMMAND_CARDS
                .iter()
                .enumerate()
                .map(|(i, p)| LabeledPoint {
                    label: format!("C{}", i + 1),
                    point: *p,
                })
                .collect(),
            regions: Vec::new(),
        },
        CoordGroup {
            id: "noblePhantasms".into(),
            label: "宝具".into(),
            points: NOBLE_PHANTASMS
                .iter()
                .enumerate()
                .map(|(i, p)| LabeledPoint {
                    label: format!("NP{}", i + 1),
                    point: *p,
                })
                .collect(),
            regions: Vec::new(),
        },
        CoordGroup {
            id: "commandSpell".into(),
            label: "令咒".into(),
            points: vec![
                LabeledPoint {
                    label: "Open".into(),
                    point: COMMAND_SPELL_BUTTON,
                },
                LabeledPoint {
                    label: "宝具解放".into(),
                    point: COMMAND_SPELL_OPTIONS[0],
                },
                LabeledPoint {
                    label: "灵基修复".into(),
                    point: COMMAND_SPELL_OPTIONS[1],
                },
                LabeledPoint {
                    label: "决定".into(),
                    point: COMMAND_SPELL_CONFIRM,
                },
            ],
            regions: Vec::new(),
        },
        CoordGroup {
            id: "supportSelect".into(),
            label: "助战选择".into(),
            points: vec![
                LabeledPoint {
                    label: "Saber".into(),
                    point: SUPPORT_TAB_SABER,
                },
                LabeledPoint {
                    label: "Archer".into(),
                    point: SUPPORT_TAB_ARCHER,
                },
                LabeledPoint {
                    label: "Lancer".into(),
                    point: SUPPORT_TAB_LANCER,
                },
                LabeledPoint {
                    label: "Rider".into(),
                    point: SUPPORT_TAB_RIDER,
                },
                LabeledPoint {
                    label: "Caster".into(),
                    point: SUPPORT_TAB_CASTER,
                },
                LabeledPoint {
                    label: "Assassin".into(),
                    point: SUPPORT_TAB_ASSASSIN,
                },
                LabeledPoint {
                    label: "Berserker".into(),
                    point: SUPPORT_TAB_BERSERKER,
                },
                LabeledPoint {
                    label: "Extra".into(),
                    point: SUPPORT_TAB_EXTRA,
                },
                LabeledPoint {
                    label: "Refresh".into(),
                    point: SUPPORT_REFRESH_BUTTON,
                },
                LabeledPoint {
                    label: "Skill Panel Toggle".into(),
                    point: SUPPORT_SKILL_PANEL_TOGGLE_BUTTON,
                },
            ],
            regions: Vec::new(),
        },
    ];

    DebugCoordinates { groups }
}
