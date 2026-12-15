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
    Other(x, y)
}

struct Game {
    wave: u32,
    frame: u64,
    hand_open: bool,
    selected: Vec<Tap>,
    taps: Vec<Tap>,
}

impl Game {
    fn tap(&mut self, input: Tap) {
        self.taps.push(input);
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
            Other(..) => {}
        }
    }

    fn reply(&mut self, req: &Value) -> Value {
        self.frame += 1;
        let frame = json!({"streamId":"game","frameId":self.frame});
        match req["cmd"].as_str().unwrap() {
            "read_battle_scene" => json!({"scene":self.wave, "total":3}),
            "find_command_cards" => json!({"cards":cards()}),
            "find_noble_phantasms" => json!({"slots":nps()}),
            "probe_skill_frame" => json!({"frame":frame,"elements":{
                (ATTACK_BUTTON_ELEMENT):true, (BATTLE_ACTION_MENU_ELEMENT):true,
                (BATTLE_DIALOG_CLOSE_ELEMENT):false
            }}),
            "probe_attack_frame" if !self.hand_open => json!({
                "frame":frame,"attack":true,"menu":true,"dialog":false,
                "battleDialog":false,"scene":[self.wave,3]
            }),
            "probe_attack_frame" => {
                let badges: Vec<_> = self
                    .selected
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
                json!({"frame":frame, "badges":badges, "dialog":false, "upright":true,
                    "returnVisible":true, "speedTwo":true, "hand":vec![80;20],
                    "npFaces":vec![60;18], "scene":(badges.len()==2).then_some([self.wave,3])})
            }
            _ => panic!("unexpected sidecar command {req}"),
        }
    }
}

struct Touch(Arc<Mutex<Game>>, Arc<BattleRunHandle>);
impl TouchBackend for Touch {
    fn tap(&mut self, x: u32, y: u32) -> Result<(), String> {
        let tap = identify(x, y);
        self.0.lock().unwrap().tap(tap);
        // End a scenario at the first preparation input, before any skill dialog.
        if matches!(tap, Other(..)) {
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
