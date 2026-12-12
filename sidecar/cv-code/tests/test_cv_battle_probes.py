from pathlib import Path

import cv2
import mash_cv.battle.probes as cv_probes
import mash_cv.detection.elements as cv_elements
import pytest

from .cv_helpers import (
    _REPO_ROOT,
    _TEST_SCREENSHOTS_DIR,
)


@pytest.mark.parametrize("width", (1280, 1600, 1920, 2560))
def test_order_change_selection_probe_uses_glow_points_without_templates(width):
    fixture = Path(__file__).resolve().parent / "test_data" / "screenshots" / "order_change_confirm_jp.png"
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
    fixture = Path(__file__).resolve().parent / "test_data" / "screenshots" / "order_change_confirm_cn.png"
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
        Path(__file__).resolve().parent / "test_data" / "screenshots" / "order_change_confirm_jp_current.png"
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

    shared = Path(_REPO_ROOT) / "src-tauri/resources/servers/shared"
    cv_session.store.load_templates(str(shared / "templates"), key_prefix="shared")
    cv_session.settings.load_config(str(shared / "cv.json"))
    img = cv2.imread(str(Path(_TEST_SCREENSHOTS_DIR).parent / "stream" / filename))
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
