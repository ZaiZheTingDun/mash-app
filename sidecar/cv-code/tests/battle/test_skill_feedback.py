"""Same-frame skill feedback with real game captures and explicit negative controls."""

import cv2
import numpy as np
import pytest

from mash_cv.battle import skill_feedback
from mash_cv.battle.skill_feedback import probe_selection_enabled, probe_skill_icon

from ..paths import DATA_DIR, SCREENSHOTS


ACTIONS = SCREENSHOTS / "battle/actions"
SIZES = [(1280, 720), (1600, 896), (1600, 900), (1600, 904), (1920, 1080), (2560, 1440)]
ICONS = (.058, .127, .196, .305, .374, .443, .553, .622, .691)
TEXT, NP_TYPE, NP_COLOR = "SelectAddInfo", "selectTreasureDeviceInfo", "commandTypeSelfTreasureDevice"


def _frames(img):
    for size in SIZES:
        scaled = cv2.resize(img, size, interpolation=cv2.INTER_AREA)
        yield size, scaled
        encoded = cv2.imencode(".jpg", scaled, [cv2.IMWRITE_JPEG_QUALITY, 70])[1]
        yield (*size, "jpeg"), cv2.imdecode(encoded, 1)


def _icon(img, slot):
    return probe_skill_icon(img, {"x": ICONS[slot], "y": .807})


def _difference(a, b):
    return np.abs(np.array(a["sample"]) - np.array(b["sample"])).mean()


def test_four_recorded_skills_keep_their_artwork_as_their_counters_appear():
    # Original frame numbers from the CN recording. Each transition adds one
    # visible counter. Other slots retain their exact prior state.
    expected = ["ready"] * 9
    previous = {}
    for number, slot in ((580, None), (690, 6), (1035, 2), (1290, 7), (1565, 1)):
        img = cv2.imread(str(ACTIONS / f"cn_skill_cooldown_{number}.jpg"))
        if slot is not None:
            expected[slot] = "cooldown"
        for size, frame in _frames(img):
            actual = [_icon(frame, i) for i in range(9)]
            assert [r["state"] for r in actual] == expected, (number, size)
            if slot is not None:
                assert _difference(actual[slot], previous[size][slot]) <= 6, (number, size)
            previous[size] = actual


def test_identical_target_artwork_does_not_hide_a_servant_change():
    first = cv2.imread(str(ACTIONS / "cn_skill_cooldown_580.jpg"))
    second = cv2.imread(str(ACTIONS / "cn_skill_cooldown_690.jpg"))
    # Simulate a swap to a servant who happens to share the same first skill.
    # Retain this skill's real counter and replace only the adjacent artwork.
    other = cv2.imread(str(ACTIONS / "cn_action_menu_real_capture.png"))
    other = cv2.resize(other, (1920, 1080), interpolation=cv2.INTER_AREA)
    second[800:940, 1130:1400] = other[800:940, 1130:1400]
    before, after = _icon(first, 6), _icon(second, 6)
    assert (before["state"], after["state"]) == ("ready", "cooldown")
    assert _difference(before, after) > 6


def test_counter_requires_both_caption_and_turn_digit():
    img = cv2.imread(str(ACTIONS / "cn_skill_cooldown_690.jpg"))
    assert _icon(img, 6)["state"] == "cooldown"
    for start, end in [(1000, 1060), (1080, 1120)]:
        corrupt = img.copy()
        corrupt[887:930, start:end] = 45
        assert _icon(corrupt, 6)["state"] == "unknown"


def test_obscured_and_sealed_artwork_cannot_confirm_a_cast():
    img = cv2.imread(str(ACTIONS / "cn_skill_cooldown_580.jpg"))
    img[826:917, 1018:1107] //= 2
    assert _icon(img, 6)["state"] == "unknown"
    # Synthetic seal over dark artwork, then a complete obstruction.
    cv2.line(img, (1022, 832), (1103, 909), (60, 60, 190), 9)
    cv2.line(img, (1103, 832), (1022, 909), (60, 60, 190), 9)
    assert _icon(img, 6)["state"] == "unknown"
    img[800:940, 980:1140] = 220
    assert _icon(img, 6)["state"] == "unknown"


def test_unavailable_digit_model_does_not_invalidate_other_probes(monkeypatch):
    def missing():
        raise FileNotFoundError

    monkeypatch.setattr(skill_feedback, "get_digit_classifier", missing)
    img = cv2.imread(str(ACTIONS / "cn_skill_cooldown_690.jpg"))
    assert _icon(img, 6)["state"] == "unknown"
    assert _icon(img, 7)["state"] == "ready"


def test_localized_counter_and_empty_slots():
    jp = cv2.imread(str(ACTIONS / "equipment.png"))
    assert _icon(jp, 0)["state"] == "cooldown"
    assert _icon(jp, 4)["state"] == "unknown"
    tw = cv2.imread(str(DATA_DIR / "tw/battle_wave_1_retry.jpg"))
    assert _icon(tw, 0)["state"] == "ready"
    assert _icon(tw, 2)["state"] == "unknown"


def _option(img, kind, count, x):
    return probe_selection_enabled(img, {
        "kind": kind, "optionCount": count, "option": {"x": x, "y": .584 if kind == TEXT else .522},
    })


@pytest.mark.parametrize("filename,kind,points,expected", [
    ("cn_skill_text_three.png", TEXT, (.414, .592, .780), (True, True, True)),
    ("cn_skill_text_disabled.png", TEXT, (.498, .749), (True, False)),
    ("cn_skill_add_info_settled.jpg", TEXT, (.498, .749), (True, True)),
    ("cn_skill_add_info_opening.jpg", TEXT, (.498, .749), (None, None)),
    ("cn_skill_add_info.jpg", TEXT, (.498, .749), (None, None)),
    ("cn_skill_add_info_closing.jpg", TEXT, (.498, .749), (None, None)),
    ("cn_skill_np_type.png", NP_TYPE, (.372, .613), (True, True)),
    ("cn_skill_np_choice.png", NP_COLOR, (.248, .496, .741), (True, True, True)),
])
def test_selection_requires_a_settled_layout_and_enabled_option(filename, kind, points, expected):
    img = cv2.imread(str(ACTIONS / filename))
    for size, frame in _frames(img):
        assert tuple(_option(frame, kind, len(points), x) for x in points) == expected, size


@pytest.mark.parametrize("filename,kind,count,x", [
    ("cn_skill_text_three.png", TEXT, 2, .498),
    ("cn_skill_text_disabled.png", TEXT, 3, .414),
    ("cn_skill_text_three.png", TEXT, 3, .219),  # Cancel
    ("cn_skill_use_dialog_confirm.png", TEXT, 2, .498),
    ("cn_skill_use_dialog_already_used.png", TEXT, 2, .749),
    ("cn_skill_np_type.png", NP_COLOR, 2, .372),
    ("cn_skill_np_choice.png", NP_TYPE, 3, .248),
    ("cn_skill_np_choice.png", NP_COLOR, 2, .372),
    ("cn_spell_np_confirm.png", NP_TYPE, 2, .372),
    ("cn_spell_target.png", NP_COLOR, 3, .496),
    ("select.png", NP_COLOR, 3, .496),
])
def test_other_dialogs_counts_and_types_are_inconclusive(filename, kind, count, x):
    img = cv2.imread(str(ACTIONS / filename))
    assert _option(img, kind, count, x) is None


def test_single_dimmed_np_and_whole_dialog_fade_are_distinct():
    img = cv2.imread(str(ACTIONS / "cn_skill_np_type.png"))
    faded = img // 2
    assert _option(faded, NP_TYPE, 2, .372) is None
    # Synthetic dimmed portrait, retaining the other lit choice for comparison.
    img[:, :img.shape[1] // 2] //= 2
    assert _option(img, NP_TYPE, 2, .372) is False
    assert _option(img, NP_TYPE, 2, .613) is True
