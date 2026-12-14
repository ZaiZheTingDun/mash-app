import cv2
import mash_cv.battle.probes as cv_probes
import mash_cv.detection.elements as cv_elements
import numpy as np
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


@pytest.mark.parametrize("filename,enabled", [
    ("cn_order_change_back_only.png", False),
    ("cn_order_change_confirm.png", True),
    ("jp_order_change_confirm.png", True),
    ("jp_order_change_confirm_current.png", True),
])
def test_order_change_button_avoids_localized_text(filename, enabled):
    image = cv2.imread(str(SCREENSHOTS / "battle/actions" / filename))
    for width in (1280, 1600, 1920, 2560):
        frame = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_AREA)
        assert cv_probes._order_change_confirm_enabled(frame) is enabled
        jpeg = cv2.imencode(".jpg", frame, [cv2.IMWRITE_JPEG_QUALITY, 70])[1]
        assert cv_probes._order_change_confirm_enabled(cv2.imdecode(jpeg, 1)) is enabled


@pytest.mark.parametrize("left,right", [(0, 0), (108, 215), (160, 160), (215, 0)])
def test_order_change_button_fade_or_mixed_samples_are_unknown(left, right):
    frame = np.full((90, 160, 3), left, dtype=np.uint8)
    frame[:, 80:] = right
    assert cv_probes._order_change_confirm_enabled(frame) is None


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


@pytest.mark.parametrize("width", (1280, 1600, 1920, 2560))
@pytest.mark.parametrize("filename,opened", [
    ("equipment.png", True),
    ("cn_action_menu_real_capture.png", False),
    ("cn_attack_button_six_enemies.png", False),
    ("cn_attack_button_alt_layout.png", False),
])
def test_master_panel_uses_all_three_button_frames(width, filename, opened):
    image = cv2.imread(str(SCREENSHOTS / "battle/actions" / filename))
    image = cv2.resize(image, (width, round(width * 9 / 16)), interpolation=cv2.INTER_AREA)
    assert cv_probes._master_panel_open(image) is opened


def test_selection_sample_separates_a_changed_dialog_from_compression():
    folder = SCREENSHOTS / "battle/actions"
    original = cv2.imread(str(folder / "cn_skill_use_dialog_confirm.png"))
    target = cv2.imread(str(folder / "select.png"))
    compressed = cv2.imdecode(cv2.imencode(".jpg", original)[1], cv2.IMREAD_COLOR)
    sample = cv_probes._selection_sample(original)
    assert len(sample) == 32
    assert sum(abs(a - b) for a, b in zip(sample, cv_probes._selection_sample(compressed))) < 8 * 32
    assert sum(abs(a - b) for a, b in zip(sample, cv_probes._selection_sample(target))) > 20 * 32
