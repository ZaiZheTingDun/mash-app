import cv2
import mash_cv.battle.probes as cv_probes
import mash_cv.detection.elements as cv_elements
import pytest

from ..paths import DATA_DIR, SCREENSHOTS, SERVERS


@pytest.mark.parametrize("width", (1280, 1600, 1920, 2560))
def test_order_change_selection_probe_uses_glow_points_without_templates(width):
    fixture = SCREENSHOTS / "battle/actions/jp_order_change_confirm.png"
    img = cv2.imread(str(fixture))
    assert img is not None
    if width != img.shape[1]:
        img = cv2.resize(img, (width, round(img.shape[0] * width / img.shape[1])))

    slot_xs = (0.107, 0.264, 0.420, 0.576, 0.732, 0.888)
    expected = (False, True, False, True, False, False)
    for slot_x, selected in zip(slot_xs, expected):
        result = cv_probes._probe_order_change_selection(img, slot_x)
        assert result["ok"] is True
        assert result["selected"] is selected, (slot_x, result)
        assert len(result["sampleLumas"]) == 1
        assert result["brightCount"] == (1 if selected else 0)


@pytest.mark.parametrize("width", (1280, 1600, 1920, 2560))
def test_order_change_selection_probe_supports_cn_marker_layout(width):
    fixture = SCREENSHOTS / "battle/actions/cn_order_change_confirm.png"
    img = cv2.imread(str(fixture))
    assert img is not None
    if width != img.shape[1]:
        img = cv2.resize(img, (width, round(img.shape[0] * width / img.shape[1])))

    slot_xs = (0.107, 0.264, 0.420, 0.576, 0.732, 0.888)
    expected = (False, True, False, True, False, False)
    for slot_x, selected in zip(slot_xs, expected):
        result = cv_probes._probe_order_change_selection(img, slot_x, server="CN")
        assert result["ok"] is True
        assert result["selected"] is selected, (slot_x, result)
        assert len(result["sampleLumas"]) == 1
        assert result["brightCount"] == (1 if selected else 0)


@pytest.mark.parametrize("width", (1280, 1600, 1920, 2560))
def test_order_change_selection_probe_matches_current_jp_capture(width):
    fixture = (
        SCREENSHOTS / "battle/actions/jp_order_change_confirm_current.png"
    )
    img = cv2.imread(str(fixture))
    assert img is not None
    if width != img.shape[1]:
        img = cv2.resize(img, (width, round(img.shape[0] * width / img.shape[1])))

    slot_xs = (0.107, 0.264, 0.420, 0.576, 0.732, 0.888)
    expected = (True, False, False, True, False, False)
    for slot_x, selected in zip(slot_xs, expected):
        result = cv_probes._probe_order_change_selection(img, slot_x, server="JP")
        assert result["ok"] is True
        assert result["selected"] is selected, (slot_x, result)
        assert len(result["sampleLumas"]) == 1
        assert result["brightCount"] == (1 if selected else 0)


@pytest.mark.parametrize(
    ("filename", "attack", "target"),
    [
        ("jp_attack_obscured_896.png", False, False),
        ("jp_attack_clear_904.png", True, False),
        ("jp_skill_target_896.png", False, True),
    ],
)
def test_jp_actionable_battle_hud_respects_overlays(cv_session, filename, attack, target):

    shared = SERVERS / "shared"
    cv_session.store.load_templates(str(shared / "templates"), key_prefix="shared")
    cv_session.settings.load_config(str(shared / "cv.json"))
    img = cv2.imread(str(DATA_DIR / "stream" / filename))
    assert cv_elements._find_element_by_name(
        cv_session.ocr_service, cv_session.settings, cv_session.store, img, "Battle", "battle_action_menu"
    )["found"]
    assert (
        cv_elements._find_element_by_name(
            cv_session.ocr_service, cv_session.settings, cv_session.store, img, "Battle", "attack_button"
        )["found"]
        is attack
    )
    assert (
        cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            img,
            "Battle",
            "skill_target_close_button",
        )["found"]
        is target
    )


class TestProbeSkillUseDialog:
    @pytest.mark.parametrize("width", [960, 1920, 2560])
    @pytest.mark.parametrize("state", ["insufficient_energy", "confirm", "already_used"])
    def test_cn_skill_energy_warning_and_cancel_are_distinct(self, cv_session, width, state):
        shared = SERVERS / "shared"
        cn = SERVERS / "cn"
        assert (
            cv_session.store.load_templates(str(shared / "templates"), key_prefix="shared")["ok"]
            is True
        )
        assert cv_session.store.load_templates(str(cn / "templates"), append=True)["ok"] is True
        assert cv_session.settings.load_config(str(shared / "cv.json"))["ok"] is True
        assert cv_session.settings.load_config(str(cn / "cv.json"), merge=True)["ok"] is True
        fixture = SCREENSHOTS / "battle/actions" / f"cn_skill_use_dialog_{state}.png"
        img = cv2.imread(str(fixture))
        assert img is not None
        if img.shape[1] != width:
            img = cv2.resize(img, (width, width * 9 // 16), interpolation=cv2.INTER_AREA)

        warning = cv_elements._find_element_by_name(
            cv_session.ocr_service, cv_session.settings, cv_session.store, img, "Battle", "skill_energy_insufficient"
        )
        cancel = cv_elements._find_element_by_name(
            cv_session.ocr_service, cv_session.settings, cv_session.store, img, "Battle", "skill_use_cancel_button"
        )
        has_warning = state == "insufficient_energy"
        assert warning["found"] is has_warning, warning
        assert cancel["found"] is not has_warning, cancel
        if cancel["found"]:
            assert cancel["x"] == pytest.approx(0.332, abs=0.01)
            assert cancel["y"] == pytest.approx(0.593, abs=0.01)
