"""Anchor-based interlude quest rows and interlude quest screens."""

import cv2
import mash_cv.detection.elements as cv_elements
import mash_cv.detection.screen as cv_screen
import mash_cv.quests.interlude_quests as cv_interlude
import numpy as np
import pytest

from ..paths import SCREENSHOTS, SERVERS

INTERLUDE = SCREENSHOTS / "quests/interlude"


@pytest.fixture(autouse=True)
def cn_interlude_assets(cv_session):
    cv_session.store.load_templates(str(SERVERS / "shared/templates"), key_prefix="shared")
    cv_session.store.load_templates(str(SERVERS / "cn/templates"), append=True)
    cv_session.settings.load_config(str(SERVERS / "shared/cv.json"))
    cv_session.settings.load_config(str(SERVERS / "cn/cv.json"), merge=True)
    yield
    return


def _interlude_fixture(filename: str) -> np.ndarray:
    image = cv2.imread(str(INTERLUDE / f"cn_{filename}"))
    assert image is not None
    return image


def test_interlude_rows_classify_normal_quick_and_locked_rows(cv_session):
    image = _interlude_fixture("interlude_list_960x540.png")

    result = cv_interlude._find_interlude_quest_rows(cv_session.store, image)

    assert [row["kind"] for row in result["rows"]] == ["quickLink", "normal", "normal"]
    assert all(row["actionable"] for row in result["rows"])
    assert all(len(row["titleSignature"]) == 32 for row in result["rows"])
    assert result["diagnostics"]["pairedRowCount"] == 3


def test_interlude_locked_row_is_not_actionable(cv_session):
    image = _interlude_fixture("interlude_locked_960x540.png")

    result = cv_interlude._find_interlude_quest_rows(cv_session.store, image)

    assert len(result["rows"]) == 1
    assert result["rows"][0]["kind"] == "quickLink"
    assert result["rows"][0]["actionable"] is False


def test_interlude_list_screen_detects_from_downscaled_capture(cv_session):
    image = _interlude_fixture("interlude_list_960x540.png")

    result = cv_screen._detect_screen(cv_session.settings, cv_session.store, image)

    assert result["screen"] == "InterludeQuest"
    assert result["score"] >= 0.7


@pytest.mark.parametrize(
    ("fixture", "expected_screen", "expected_choices"),
    [
        ("dialogue", "Dialog", []),
        ("dialogue_one_choice", "Dialog", [0.392]),
        ("dialogue_two_choices", "Dialog", [0.305, 0.479]),
        ("dialogue_skip_confirm", "DialogSkipConfirm", []),
        ("interlude_list", "InterludeQuest", []),
    ],
)
def test_interlude_dialogue_choices_are_detected_by_box_and_sorted(
    cv_session, fixture, expected_screen, expected_choices
):
    image = _interlude_fixture(f"{fixture}_960x540.png")
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == expected_screen
    choices = cv_interlude._find_interlude_dialogue_choices(image)
    assert [choice["y"] for choice in choices] == pytest.approx(expected_choices, abs=0.006)
    assert all(choice["x"] == 0.5 for choice in choices)


def test_interlude_unsatisfied_formation_dialog_is_detected_from_covered_team_page(cv_session):
    image = _interlude_fixture("formation_unsatisfied_960x540.png")
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == "FormationUnsatisfiedDialog"
    close = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        image,
        "FormationUnsatisfiedDialog",
        "close",
    )
    assert close["found"]
    assert (close["x"], close["y"]) == pytest.approx((0.5, 0.84), abs=0.01)


def test_interlude_formation_source_dialog_is_not_misclassified_as_team_page(cv_session):
    image = _interlude_fixture("formation_source_1920x1080.png")
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == "FormationSourceDialog"
    source = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        image,
        "FormationSourceDialog",
        "support_formation_source",
    )
    assert source["found"]
    assert (source["x"], source["y"]) == pytest.approx((0.656, 0.673), abs=0.015)


def test_interlude_formation_condition_dialog_precedes_team_confirmation(cv_session):
    image = _interlude_fixture("formation_condition_1920x1080.png")
    for frame in (image, cv2.resize(image, (960, 540), interpolation=cv2.INTER_AREA)):
        assert cv_screen._detect_screen(cv_session.settings, cv_session.store, frame)["screen"] == "FormationConditionDialog"
        assert (
            cv_screen._detect_screen(
                cv_session.settings,
                cv_session.store,
                frame,
                ["FormationConditionDialog", "TeamConfirmInterlude"],
            )["screen"]
            == "FormationConditionDialog"
        )
        close = cv_elements._find_element(
            cv_session.store,
            frame,
            "interlude/button_close",
            {"x": 0.37, "y": 0.78, "w": 0.26, "h": 0.12},
            0.75,
            template_reference_width=1920,
        )
        assert close["found"]
        assert (close["x"], close["y"]) == pytest.approx((0.5, 0.84), abs=0.01)


@pytest.mark.parametrize("width", [1920, 960])
def test_interlude_restricted_slot_and_frontline_dialog(cv_session, width):
    def fixture(name):
        image = _interlude_fixture(f"{name}_1920x1080.png")
        return cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_AREA)

    restricted = fixture("restricted_slot")
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, restricted)["screen"] == "TeamConfirmInterlude"
    point = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        restricted,
        "TeamConfirmInterlude",
        "restricted_slot",
    )
    assert point["found"]
    assert (point["x"], point["y"]) == pytest.approx((0.105, 0.429), abs=0.01)
    assert not cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        restricted,
        "TeamConfirmInterlude",
        "restricted_slot_npc_badge",
    )["found"]

    filled = _interlude_fixture("restricted_slot_filled_1920x1080.png")
    assert cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        filled,
        "TeamConfirmInterlude",
        "restricted_slot_npc_badge",
    )["found"]
    assert not cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        filled,
        "TeamConfirmInterlude",
        "restricted_servant_required",
    )["found"]
    assert cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        filled,
        "TeamConfirmInterlude",
        "restricted_slot",
    )["found"]

    required = fixture("restricted_servant_required")
    assert cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        required,
        "TeamConfirmInterlude",
        "restricted_servant_required",
    )["found"]
    assert not cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        required,
        "TeamConfirmInterlude",
        "restricted_slot_npc_badge",
    )["found"]

    ordinary = fixture("ordinary_empty_slot")
    assert not cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        ordinary,
        "TeamConfirmInterlude",
        "restricted_slot",
    )["found"]
    assert cv_screen._detect_screen(
        cv_session.settings, cv_session.store, fixture("frontline_incomplete")
    )["screen"] == "FrontlineIncompleteDialog"


@pytest.mark.parametrize("width", [1920, 960])
def test_interlude_skill_power_up_requires_title_and_continue_prompt(cv_session, width):
    image = _interlude_fixture("skill_power_up_1920x1080.png")
    frame = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_AREA)
    title_region = {"x": 0.58, "y": 0.16, "w": 0.30, "h": 0.20}
    prompt_region = {"x": 0.28, "y": 0.80, "w": 0.44, "h": 0.20}

    def probe(image, key, region):
        return cv_elements._probe_template(
            cv_session.store,
            image,
            {
                "templateKey": key,
                "region": region,
                "threshold": 0.80,
                "templateReferenceWidth": 1920,
            },
        )

    title = "interlude/text_skill_power_up"
    prompt = "interlude/skill_power_up_continue_prompt"
    assert not probe(frame, "enhancement/result_click_prompt", prompt_region)["found"]
    assert probe(frame, title, title_region)["found"]
    match = probe(frame, prompt, prompt_region)
    assert match["found"]
    assert (match["x"], match["y"]) == pytest.approx((0.50, 0.93), abs=0.01)

    title_only = frame.copy()
    title_only[round(width * 9 / 16 * 0.80):] = 0
    assert probe(title_only, title, title_region)["found"]
    assert not probe(title_only, prompt, prompt_region)["found"]


def test_interlude_stage_menu_matches_the_bottom_right_button(cv_session):
    region = {"x": 0.85, "y": 0.80, "w": 0.15, "h": 0.20}

    def probe(fixture):
        return cv_elements._find_element(
            cv_session.store,
            _interlude_fixture(fixture),
            "interlude/button_stage_menu",
            region,
            0.90,
            template_reference_width=1920,
        )

    menu = probe("stage_menu_960x540.png")
    assert menu["found"]
    assert (menu["x"], menu["y"]) == pytest.approx((0.926, 0.903), abs=0.01)
    assert not probe("dialogue_960x540.png")["found"]
    assert not probe("interlude_unlocked_960x540.png")["found"]


def test_interlude_formation_unsatisfied_dialog_is_distinct_from_team_confirm(cv_session):
    image = _interlude_fixture("formation_unsatisfied_960x540.png")
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == "FormationUnsatisfiedDialog"
    close = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        image,
        "FormationUnsatisfiedDialog",
        "close",
    )
    assert close["found"]
    assert (close["x"], close["y"]) == pytest.approx((0.5, 0.84), abs=0.01)


def test_interlude_master_mission_update_takes_priority_over_stage_list(cv_session):
    image = _interlude_fixture("master_mission_update_960x540.png")
    assert cv_screen._detect_screen(
        cv_session.settings, cv_session.store, image, ["InterludeStage"]
    )["screen"] == "InterludeStage"
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == "MasterMissionUpdate"
    close = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        image,
        "MasterMissionUpdate",
        "close",
    )
    assert close["found"]
    assert (close["x"], close["y"]) == pytest.approx((0.34, 0.77), abs=0.01)
    profile = _interlude_fixture("servant_profile_update_960x540.png")
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, profile)["screen"] == "ServantProfileUpdate"


def test_interlude_dialogue_battle_variation_is_a_separate_confirmation(cv_session):
    image = _interlude_fixture("dialogue_battle_variation_960x540.png")
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == "DialogueBattleQuestConfirm"
    start = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        image,
        "DialogueBattleQuestConfirm",
        "start",
    )
    assert start["found"]
    assert (start["x"], start["y"]) == pytest.approx((0.647, 0.738), abs=0.01)
    regular = _interlude_fixture("interlude_list_960x540.png")
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, regular)["screen"] == "InterludeQuest"


def test_interlude_second_retreat_confirmation_detects_decide_button(cv_session):
    image = _interlude_fixture("retreat_confirm_960x540.png")
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == "RetreatConfirm"
    button = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        image,
        "RetreatConfirm",
        "confirm_retreat",
    )
    assert button["found"]
    assert (button["x"], button["y"]) == pytest.approx((0.652, 0.479), abs=0.01)
    profile = _interlude_fixture("servant_profile_update_960x540.png")
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, profile)["screen"] != "RetreatConfirm"


def test_newly_unlocked_interlude_detects_the_go_button_not_profile_close(cv_session):
    unlocked = _interlude_fixture("interlude_unlocked_960x540.png")
    profile = _interlude_fixture("servant_profile_update_960x540.png")
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, unlocked)["screen"] == "InterludeUnlocked"
    button = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        unlocked,
        "InterludeUnlocked",
        "go_to_interlude",
    )
    assert button["found"]
    assert (button["x"], button["y"]) == pytest.approx((0.657, 0.771), abs=0.01)
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, profile)["screen"] == "ServantProfileUpdate"
    assert not cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        profile,
        "InterludeUnlocked",
        "go_to_interlude",
    )["found"]


def test_cn_rank_up_unlock_notice_detects_its_center_close_button(cv_session):
    screen = "InterludeCompletion"
    image = _interlude_fixture("rank_up_unlock.jpg")

    assert (
        cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"]
        == screen
    )
    for name in ("rank_up_unlock_title", "rank_up_unlock_open"):
        assert cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            image,
            screen,
            name,
        )["found"], name
    close = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        image,
        screen,
        "rank_up_unlock_close",
    )
    assert close["found"], close
    assert 0.47 < close["x"] < 0.53
    assert 0.74 < close["y"] < 0.84

    for fixture in (
        "profile_update.jpg",
        "start_confirm.jpg",
        "story_confirm.jpg",
        "quest_reward.jpg",
    ):
        other = _interlude_fixture(fixture)
        assert not cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            other,
            screen,
            "rank_up_unlock_title",
        )["found"], fixture


def test_interlude_dialogue_three_choices_without_text():
    frame = np.zeros((540, 960, 3), dtype=np.uint8)
    for y in (134, 228, 322):
        frame[y : y + 4, 105:855] = (185, 112, 75)
    choices = cv_interlude._find_interlude_dialogue_choices(frame)
    assert [choice["y"] for choice in choices] == pytest.approx(
        [0.203, 0.377, 0.551], abs=0.006
    )
