//! Exercise the real Battle/Attack handlers through the sidecar protocol and
//! physical touch coordinates. Only the game, desktop and clock are offline.
use super::*;
use crate::runner::tests::{command_card, minimal_run_config_json, np_slot};
use serde_json::{json, Value};

const SIZE: (u32, u32) = (1920, 1080);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tap {
    Card(u32),
    Np(u32),
    Attack,
    Back,
    Skill(usize, usize),
    Target(usize),
    Skip,
    Other(u32, u32),
}
use Tap::*;

fn cards() -> Vec<CommandCardMatch> {
    (0..5)
        .map(|i| {
            let mut c = command_card(i, Some([150, 16, 2][i as usize % 3]), Some("b"), None);
            c.x = 0.1 + 0.2 * f64::from(i);
            c.y = 0.7;
            c.card_region.x = c.x - 0.05;
            c.card_region.y = c.y - 0.05;
            c
        })
        .collect()
}

fn nps() -> Vec<NoblePhantasmMatch> {
    (0..3)
        .map(|i| {
            let mut n = np_slot(i, true);
            n.card_ready = Some(true);
            n.card_region.x = 0.25 + 0.2 * f64::from(i);
            n.card_region.y = 0.25;
            n.gauge_hundreds_visible = Some(true);
            n
        })
        .collect()
}

fn identify(x: u32, y: u32) -> Tap {
    let hit = |p: Point| p.to_physical(SIZE.0, SIZE.1) == (x, y);
    if hit(ATTACK_BUTTON) {
        return Attack;
    }
    if hit(ATTACK_SCREEN_RETURN) {
        return Back;
    }
    for c in cards() {
        if hit(Point::new(c.x, c.y)) {
            return Card(c.slot);
        }
    }
    for n in nps() {
        if hit(rect_center(&n.card_region)) {
            return Np(n.slot);
        }
    }
    for (i, skills) in SERVANT_SKILLS.iter().enumerate() {
        if let Some(j) = skills.iter().position(|&p| hit(p)) {
            return Skill(i, j);
        }
    }
    if let Some(i) = SKILL_TARGETS.iter().position(|&p| hit(p)) {
        return Target(i);
    }
    if hit(SKIP_ANIMATION_BUTTON) {
        return Skip;
    }
    Other(x, y)
}

#[derive(Clone, Copy)]
enum FrameFault {
    Missing,
    Duplicate,
    Unreadable,
    Delayed,
}

#[derive(Default)]
struct Faults {
    // Number of touches before the HUD can be read, including ignored ones.
    hide_wave_until: usize,
    // Intermittent HUD obscuration and a stream gap covering the whole chain.
    pair_reads_left: Option<usize>,
    skip_chain_to_next_wave: bool,
    // Acknowledge the touch without changing any selection.
    miss: std::collections::VecDeque<Tap>,
    // Keep publishing the previous selection until this feedback arrives.
    feedback: std::collections::VecDeque<FrameFault>,
}

struct Game {
    faults: Faults,
    skill_response: Option<&'static str>,
    prior: Vec<Tap>,
    wave: u32,
    frame: u64,
    hand_open: bool,
    selected: Vec<Tap>,
    taps: Vec<Tap>,
}

impl Game {
    fn tap(&mut self, input: Tap) {
        self.taps.push(input);
        self.prior.clone_from(&self.selected);
        if self.faults.miss.front() == Some(&input) {
            self.faults.miss.pop_front();
            return;
        }
        match input {
            Attack | Back => {
                self.hand_open = input == Attack;
                self.selected.clear();
            }
            Card(_) | Np(_) => {
                assert!(self.hand_open && self.selected.len() < 3);
                if let Some(i) = self.selected.iter().position(|&s| s == input) {
                    self.selected.remove(i);
                } else {
                    self.selected.push(input);
                }
            }
            Skill(..) | Target(_) | Skip | Other(..) => {}
        }
    }

    fn reply(&mut self, req: &Value) -> Value {
        self.frame += 1;
        let frame = json!({"streamId":"game","frameId":self.frame});
        let wave = (self.taps.len() >= self.faults.hide_wave_until).then_some(self.wave);
        match req["cmd"].as_str().unwrap() {
            "read_battle_scene" => json!({"scene":wave, "total":3}),
            "find_command_cards" => json!({"cards":cards()}),
            "find_noble_phantasms" => json!({"slots":nps()}),
            "probe_skill_frame" => {
                let key = if matches!(self.taps.last(), Some(Skill(..))) {
                    self.skill_response.unwrap_or("menu")
                } else {
                    "menu"
                };
                let mut out = actions::battle_simulation::frames()["frames"][key]["result"].clone();
                out["frame"] = frame;
                if req["excludeSpellTarget"] == true && key == "target" {
                    out["spellTarget"] = json!(false);
                }
                for name in ["selection", "dialog", "masterPanel"] {
                    if req[name].is_null() {
                        out[name] = Value::Null;
                    }
                }
                out["elements"].as_object_mut().unwrap().retain(|name, _| {
                    req["elements"]
                        .as_array()
                        .is_some_and(|v| v.iter().any(|e| e == name))
                });
                out
            }
            "probe_attack_frame" if !self.hand_open => json!({
                "frame":frame,"attack":true,"menu":true,"dialog":false,
                "battleDialog":false,"scene":wave.map(|w|[w,3])
            }),
            "probe_attack_frame"
                if self.faults.skip_chain_to_next_wave
                    && self.selected.len() == 3
                    && !req["exitScreens"].is_null() =>
            {
                json!({
                    "frame":frame,"dialog":false,"battleDialog":false,"attack":true,"menu":true,
                    "exitScreen":"Battle","scene":[self.wave+1,3]
                })
            }
            "probe_attack_frame" => {
                let fault = (!self.taps.is_empty())
                    .then(|| self.faults.feedback.pop_front())
                    .flatten();
                let selection = match fault {
                    Some(FrameFault::Missing) => return json!({"frame":null}),
                    Some(FrameFault::Duplicate) => return json!({"frame":req["after"]}),
                    Some(FrameFault::Unreadable) => return json!({"frame":frame}),
                    Some(FrameFault::Delayed) => &self.prior,
                    None => &self.selected,
                };
                let badges: Vec<_> = selection
                    .iter()
                    .map(|t| {
                        let (kind, slot) = match t {
                            Card(i) => ("card", i),
                            Np(i) => ("np", i),
                            _ => unreachable!(),
                        };
                        json!({"kind":kind,"slot":slot,"expanding":false})
                    })
                    .collect();
                let pair = wave.filter(|_| badges.len() == 2).filter(|_| {
                    if let Some(count) = &mut self.faults.pair_reads_left {
                        if *count == 0 {
                            return false;
                        }
                        *count -= 1;
                    }
                    true
                });
                json!({"frame":frame, "badges":badges, "dialog":false, "upright":true,
                    "returnVisible":true, "speedTwo":true, "hand":vec![80;20],
                    "npFaces":vec![60;18], "scene":pair.map(|w|[w,3])})
            }
            _ => panic!("unexpected sidecar command {req}"),
        }
    }
}

struct Touch(Arc<Mutex<Game>>, Arc<BattleRunHandle>);
impl TouchBackend for Touch {
    fn tap(&mut self, x: u32, y: u32) -> Result<(), String> {
        let tap = identify(x, y);
        let mut game = self.0.lock().unwrap();
        game.tap(tap);
        if matches!(tap, Other(..)) || (matches!(tap, Skill(..)) && game.skill_response.is_none()) {
            self.1.request_stop();
        }
        Ok(())
    }
    fn swipe(&mut self, _: (u32, u32), _: (u32, u32), _: u32) -> Result<(), String> {
        unreachable!()
    }
    fn swipe_with_settle(
        &mut self,
        _: (u32, u32),
        _: (u32, u32),
        _: u32,
        _: u32,
    ) -> Result<(), String> {
        unreachable!()
    }
    fn name(&self) -> &'static str {
        "replay"
    }
}

struct Replay {
    runner: Runner,
    game: Arc<Mutex<Game>>,
    _profile: tempfile::TempDir,
}

impl Replay {
    fn new(wave: u32, scenes: Value) -> Self {
        let game = Arc::new(Mutex::new(Game {
            faults: Faults::default(),
            skill_response: None,
            prior: vec![],
            wave,
            frame: 0,
            hand_open: true,
            selected: Vec::new(),
            taps: Vec::new(),
        }));
        let frames = game.clone();
        let sidecar = SidecarClient::responding(move |req| {
            if matches!(req["cmd"].as_str(), Some("stop_stream" | "release_ocr")) {
                return Ok(json!({"ok":true}));
            }
            Ok(frames.lock().unwrap().reply(req))
        });
        let root = tempfile::tempdir().unwrap();
        let app = crate::ProfileApp::offline(root.path());
        let session = crate::commands::automation::AutomationSession {
            adb: Adb::from_ready_serial(&app, root.path().join("no-adb"), "offline".into()),
            sidecar,
            input_size: SIZE,
            frame_size: SIZE,
        };
        let mut config = minimal_run_config_json();
        config["servantSelections"] = json!([
            {"memberId":"slot-1","slotIndex":0,"servantId":150},
            {"memberId":"slot-2","slotIndex":1,"servantId":16},
            {"memberId":"slot-4","slotIndex":3,"servantId":315},
            {"memberId":"slot-5","slotIndex":4,"servantId":37},
        ]);
        config["supportServantId"] = json!(2);
        config["supportSlotIndex"] = json!(2);
        config["supportMemberId"] = json!("slot-3");
        let run_id = uuid::Uuid::new_v4();
        let run = Arc::new(BattleRunHandle::new(run_id, RunnerState::Running, None));
        let plan = BattlePlan {
            config: serde_json::from_value(config).unwrap(),
            scenes: serde_json::from_value(scenes).unwrap(),
            advanced_mode: false,
            advanced_scenes: vec![],
            server: Server::Cn,
            #[cfg(dev)]
            run_id,
        };
        let resources = BattleResources {
            assets_dir: None,
            ce_assets_dir: None,
            mystic_code_item_templates: vec![],
            team_check_targets: TeamCheckPlan {
                formation: vec![],
                owned_grand: vec![],
            },
            mystic_code_name: None,
        };
        let mut runner = Runner::new(
            session,
            plan,
            resources,
            app,
            run.clone(),
            Arc::default(),
            None,
        );
        runner.touch = Box::new(Touch(game.clone(), run));
        runner.replay_time = Some(Instant::now());
        Self {
            runner,
            game,
            _profile: root,
        }
    }

    fn inject(&self, faults: Faults) {
        self.game.lock().unwrap().faults = faults;
    }

    fn takeover(&mut self) {
        self.runner
            .transition_battle_flow(BattleFlowEvent::AttackScreenDetected);
        self.runner.handle_attack().unwrap();
        self.assert_running();
    }

    fn next_turn(&mut self) {
        {
            let mut game = self.game.lock().unwrap();
            assert_eq!(game.selected.len(), 3);
            game.hand_open = false;
        }
        self.runner
            .handle_battle(&mut BattleWait::default())
            .unwrap();
        self.assert_running();
    }

    fn assert_running(&self) {
        let state = self.runner.run.state.lock().unwrap().clone();
        assert_eq!(state, RunnerState::Running, "inputs: {:?}", self.taps());
    }

    fn taps(&self) -> Vec<Tap> {
        self.game.lock().unwrap().taps.clone()
    }
}

#[test]
fn takeover_keeps_a_manual_card_and_executes_the_next_turn() {
    let mut replay = Replay::new(
        1,
        json!([{"id":"wave","turns":[{"id":"one"},
        {"id":"two","attackPriority":[{"id":"np","card":"servant_2_np"}]}]}]),
    );
    replay.game.lock().unwrap().selected.push(Card(4));
    replay.takeover();
    replay.next_turn();
    assert_eq!(
        replay.taps(),
        [Card(0), Card(1), Attack, Np(1), Card(0), Card(1)]
    );
    assert!(replay.runner.battle.awaiting_attack_resolution());
}

#[test]
fn delayed_feedback_with_frame_gaps_does_not_toggle_a_selected_card() {
    use FrameFault::*;
    let mut replay = Replay::new(1, json!([{"id":"wave","turns":[{"id":"one"}]}]));
    replay.inject(Faults {
        feedback: [Delayed, Missing, Duplicate, Unreadable, Delayed].into(),
        ..Default::default()
    });
    replay.takeover();
    assert_eq!(replay.taps(), [Card(0), Card(1), Card(2)]);
    assert!(replay.runner.battle.awaiting_attack_resolution());
}

#[test]
fn a_missed_pick_is_retried_only_once_per_slot() {
    for (i, pick) in [Card(0), Card(1), Card(2)].into_iter().enumerate() {
        let mut replay = Replay::new(1, json!([{"id":"wave","turns":[{"id":"one"}]}]));
        replay.inject(Faults {
            hide_wave_until: 1,
            miss: [pick].into(),
            ..Default::default()
        });
        replay.takeover();
        let mut expected = vec![Card(0), Card(1), Card(2)];
        expected.insert(i, pick);
        assert_eq!(replay.taps(), expected);
        assert!(replay.runner.battle.awaiting_attack_resolution());
    }
}

#[test]
fn skipped_preparation_never_retires_a_servant_who_joins_after_an_np() {
    // T1 was taken over without swapping. Habetrot is still in reserve
    // when T2 filters her skill, and joins only after Arash's NP.
    let mut replay = Replay::new(
        1,
        json!([{"id":"wave","turns":[
            {"id":"one","preparationActions":[{"id":"swap","type":"equipment","skill":"skill_3",
                "orderChange":{"front":"servant_1","frontMemberId":"slot-1","frontServantId":150,
                    "back":"servant_4","backMemberId":"slot-4","backServantId":315}}]},
            {"id":"two","preparationActions":[{"id":"retire","type":"servant",
                "servant":"servant_1","servantId":315,"servantMemberId":"slot-4","skill":"skill_3",
                "target":"servant_3","targetMemberId":"slot-3","targetIsSupport":true}],
                "attackPriority":[{"id":"arash","card":"servant_2_np"}]},
            {"id":"three","preparationActions":[{"id":"buff","type":"servant",
                "servant":"servant_1","servantId":37,"servantMemberId":"slot-5","skill":"skill_2"}]}
        ]}]),
    );
    replay.takeover();
    replay.next_turn();
    assert_eq!(
        replay.taps(),
        [Card(0), Card(1), Card(2), Attack, Np(1), Card(0), Card(1)]
    );
    replay.next_turn();
    assert_eq!(
        &replay.taps()[7..],
        &[Attack, Card(0), Card(1), Card(2)],
        "Waver is still in reserve; never press his skill on Habetrot"
    );
    let (ids, _) = frontline_party_ids_and_supports(&replay.runner.normal_current_party_members());
    assert_eq!(ids, [Some(150), Some(315), Some(2)]);
}

#[test]
fn only_an_applied_habetrot_skill_retires_her_at_turn_end() {
    for (response, after) in [("target", 37), ("used", 315)] {
        let mut replay = Replay::new(
            1,
            json!([{"id":"wave","turns":[
                {"id":"one","attackPriority":[{"id":"arash","card":"servant_2_np"}]},
                {"id":"two","preparationActions":[{"id":"retire","type":"servant",
                    "servant":"servant_2","servantId":315,"servantMemberId":"slot-4","skill":"skill_3",
                    "target":"servant_3","targetMemberId":"slot-3","targetIsSupport":true}]},
                {"id":"three"}
            ]}]),
        );
        replay.game.lock().unwrap().skill_response = Some(response);
        replay.takeover();
        replay.next_turn();
        replay.next_turn();
        let mut expected = vec![Np(1), Card(0), Card(1), Skill(1, 2)];
        if response == "target" {
            expected.push(Target(2));
        }
        expected.extend([
            Skip,
            Attack,
            Card(0),
            Card(1),
            Card(2),
            Attack,
            Card(0),
            Card(1),
            Card(2),
        ]);
        assert_eq!(replay.taps(), expected);
        let (ids, _) =
            frontline_party_ids_and_supports(&replay.runner.normal_current_party_members());
        assert_eq!(ids, [Some(150), Some(after), Some(2)], "{response}");
    }
}

#[test]
fn wave_first_visible_during_retry_preserves_the_np_and_advances_the_turn() {
    let mut replay = Replay::new(
        2,
        json!([
            {"id":"one","turns":[{"id":"first"}]},
            {"id":"two","turns":[{"id":"second"},
                {"id":"second-next","attackPriority":[{"id":"np","card":"servant_1_np"}]}]}
        ]),
    );
    replay.game.lock().unwrap().selected = vec![Np(1), Card(0)];
    replay.inject(Faults {
        hide_wave_until: 1,
        miss: [Card(1)].into(),
        ..Default::default()
    });
    replay.takeover();
    assert_eq!(replay.taps(), [Card(1), Card(1)]);
    replay.next_turn();
    assert_eq!(
        &replay.taps()[2..],
        &[Attack, Np(0), Card(0), Card(1)],
        "must run wave 2 turn 2"
    );
    let (ids, _) = frontline_party_ids_and_supports(&replay.runner.normal_current_party_members());
    assert_eq!(
        ids,
        [Some(150), Some(315), Some(2)],
        "Arash submitted his NP"
    );
}

#[test]
fn reopened_ordinary_hand_does_not_require_the_previous_waves_gauge() {
    // Identify the wave before tapping, before retrying or only after retrying.
    for hide_wave_until in 2..=4 {
        use crate::commands::settings::NoblePhantasmDetectionMode;
        let mut replay = Replay::new(
            2,
            json!([
                {"id":"one","turns":[{"id":"first","attackPriority":[{"id":"np","card":"servant_1_np"}]}]},
                {"id":"two","turns":[{"id":"second"}]}
            ]),
        );
        replay.runner.config.noble_phantasm_detection_mode =
            NoblePhantasmDetectionMode::GaugeBeforeAttack;
        replay.inject(Faults {
            hide_wave_until,
            miss: [Card(1), Card(1)].into(),
            ..Default::default()
        });
        replay.takeover();
        assert_eq!(
            replay.taps(),
            [
                Np(0),
                Card(0),
                Card(1),
                Card(1),
                Back,
                Attack,
                Card(0),
                Card(1),
                Card(2)
            ]
        );
        assert!(replay.runner.battle.awaiting_attack_resolution());
    }
}

#[test]
fn refreshed_priority_can_select_a_new_np_without_toggling_existing_cards() {
    for late_retry in [false, true] {
        let mut replay = Replay::new(
            2,
            json!([
                {"id":"one","turns":[{"id":"first"}]},
                {"id":"two","turns":[{"id":"second","attackPriority":[{"id":"np","card":"servant_2_np"}]}]}
            ]),
        );
        replay.inject(Faults {
            hide_wave_until: if late_retry { 3 } else { 2 },
            miss: if late_retry {
                [Card(2)].into()
            } else {
                Default::default()
            },
            ..Default::default()
        });
        replay.takeover();
        let mut expected = vec![Card(0), Card(1)];
        if late_retry {
            expected.push(Card(2));
        }
        expected.push(Np(1));
        assert_eq!(replay.taps(), expected);
        assert!(replay.runner.battle.awaiting_attack_resolution());
    }
}

#[test]
fn refreshed_hand_keeps_the_only_pair_hud_when_the_chain_is_missed() {
    for late_retry in [false, true] {
        let mut replay = Replay::new(
            2,
            json!([
                {"id":"one","turns":[{"id":"first"}]},
                {"id":"two","turns":[{"id":"second"}]}
            ]),
        );
        replay.inject(Faults {
            hide_wave_until: if late_retry { 3 } else { 2 },
            miss: if late_retry {
                [Card(2)].into()
            } else {
                Default::default()
            },
            pair_reads_left: Some(1),
            skip_chain_to_next_wave: true,
            ..Default::default()
        });
        replay.takeover();
        assert_eq!(replay.taps().len(), if late_retry { 4 } else { 3 });
        assert!(replay.runner.battle.awaiting_attack_resolution());
    }
}
