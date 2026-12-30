import os

import cv2
import mash_cv.detection.elements as cv_elements
import mash_cv.support.anchors as cv_anchors
import mash_cv.support.grand as cv_grand
import mash_cv.support.recognition as cv_recognition
import mash_cv.support.scores as cv_scores
import mash_cv.support.skills as cv_skills
import numpy as np
import pytest
from mash_cv.core.templates import TemplateLoadError

from ..cv_helpers import _load_cn_support_templates
from ..paths import CN_TEMPLATES, DATA_DIR, JP_TEMPLATES, SCREENSHOTS, SERVERS, SUPPORT_FIXTURES


def test_portrait_only_row_keeps_details_without_borrowing_next_level(cv_session, monkeypatch):
    _load_cn_support_templates(cv_session)
    image = cv2.imread(str(SUPPORT_FIXTURES / "cn_skill_levels_6_10_6.png"))
    costume = str(SUPPORT_FIXTURES / "face_servant_220_2300240.png")
    image[300:489, 77:313] = cv2.resize(cv2.imread(costume), (236, 236))[:189]

    class Ocr:
        def text_recognizer(self, _crops):
            # The next portrait's low servant level can overlap the NP band in Y.
            labels = ("Lv.100/100", "", "", "Lv.5", "太公望", "打神鞭 等级4")
            return [(v, .99) for v in labels], None

        def __call__(self, _crop):
            return [], None

    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", Ocr)
    result = cv_recognition._find_supports(
        cv_session.ocr_service, cv_session.store, image, cv_recognition.SUPPORT_LIST_REGION,
        "BB", ["C.C.C."], .65, .65, .10, include_support_details=True,
        support_faces={"expected": [costume], "competitorSizes": []},
    )
    row, = result["supports"]
    diag = result["diagnostics"]
    assert len(diag["confirmButtonAnchors"]) == len(diag["grandIconAnchorScores"]) >= 2
    assert row["scoreAnchor"]["y"] == diag["confirmButtonAnchors"][0]["y"]
    assert .35 < row["tap"]["y"] < .49
    assert row["nameScore"] == row["npScore"] == 0
    assert row["nameText"] == row["npText"] == ""
    assert row["npLevel"] is None
    assert row["skillLevels"] == [6, 10, 6]


def test_support_skill_details_from_habetrot_screenshot(cv_session, monkeypatch):

    cv_session.ocr_service.set_server("CN")
    _load_cn_support_templates(cv_session)

    try:
        img = cv2.imread(os.path.join(SUPPORT_FIXTURES, "cn_skill_levels_1_10_1.png"))
        assert img is not None
        result = cv_recognition._find_supports(
            cv_session.ocr_service,
            cv_session.store,
            img,
            cv_recognition.SUPPORT_LIST_REGION,
            "哈贝特洛特",
            ["为你纺织的时光之轮"],
            cv_recognition.SUPPORT_NAME_THRESHOLD,
            cv_recognition.SUPPORT_NP_THRESHOLD,
            cv_recognition.SUPPORT_ROW_PAIR_DY,
            True,
        )
        assert len(result["supports"]) == 1
        owned = result["supports"][0]
        assert owned["npLevel"] == 5
        assert owned["skillPanel"] == "owned"
        assert owned["skillLevels"] == [1, 10, 1]

        scaled = cv2.resize(img, (1920, 1080), interpolation=cv2.INTER_AREA)
        result = cv_recognition._find_supports(
            cv_session.ocr_service,
            cv_session.store,
            scaled,
            cv_recognition.SUPPORT_LIST_REGION,
            "哈贝特洛特",
            ["为你纺织的时光之轮"],
            cv_recognition.SUPPORT_NAME_THRESHOLD,
            cv_recognition.SUPPORT_NP_THRESHOLD,
            cv_recognition.SUPPORT_ROW_PAIR_DY,
            True,
        )
        assert result["supports"][0]["skillLevels"] == [1, 10, 1]

        row_region = result["supports"][0]["rowRegion"]
        get_ocr = cv_session.ocr_service.get_ocr
        monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: None)
        panel, skill_levels, append_levels = cv_skills._support_extract_skill_details(
            cv_session.store, scaled, row_region
        )
        monkeypatch.setattr(cv_session.ocr_service, "get_ocr", get_ocr)
        assert panel == "owned"
        assert skill_levels == [1, 10, 1]
        assert append_levels == []
    finally:
        cv_session.ocr_service.set_server("JP")


def test_support_skill_details_use_dedicated_digit_templates_for_non_ten_levels(cv_session):

    cv_session.ocr_service.set_server("CN")
    _load_cn_support_templates(cv_session)
    img = cv2.imread(os.path.join(SUPPORT_FIXTURES, "cn_skill_levels_2_10_5.png"))
    assert img is not None

    try:
        result = cv_recognition._find_supports(
            cv_session.ocr_service,
            cv_session.store,
            img,
            cv_recognition.SUPPORT_LIST_REGION,
            "哈贝特洛特",
            ["为你纺织的时光之轮"],
            cv_recognition.SUPPORT_NAME_THRESHOLD,
            cv_recognition.SUPPORT_NP_THRESHOLD,
            cv_recognition.SUPPORT_ROW_PAIR_DY,
            True,
        )
        assert len(result["supports"]) == 1
        row = result["supports"][0]
        assert row["skillPanel"] == "owned"
        assert row["skillLevels"] == [2, 10, 5]
        assert row["appendSkillLevels"] == []
        assert row["skillLevelDiagnostics"][0]["source"] == "support_template"
        assert row["skillLevelDiagnostics"][1]["source"] == "support_template10"
        assert row["skillLevelDiagnostics"][2]["source"] == "support_template"
    finally:
        cv_session.ocr_service.set_server("JP")


def test_support_skill_details_do_not_treat_six_as_ten(cv_session):

    cv_session.ocr_service.set_server("CN")
    _load_cn_support_templates(cv_session)
    img = cv2.imread(os.path.join(SUPPORT_FIXTURES, "cn_skill_levels_6_10_6.png"))
    assert img is not None

    try:
        result = cv_recognition._find_supports(
            cv_session.ocr_service,
            cv_session.store,
            img,
            cv_recognition.SUPPORT_LIST_REGION,
            "哈贝特洛特",
            ["为你纺织的时光之轮"],
            cv_recognition.SUPPORT_NAME_THRESHOLD,
            cv_recognition.SUPPORT_NP_THRESHOLD,
            cv_recognition.SUPPORT_ROW_PAIR_DY,
            True,
        )
        assert len(result["supports"]) == 1
        row = result["supports"][0]
        assert row["skillPanel"] == "owned"
        assert row["skillLevels"] == [6, 10, 6]
        assert row["appendSkillLevels"] == []
    finally:
        cv_session.ocr_service.set_server("JP")


@pytest.mark.parametrize("size", [None, (1920, 1080), (1280, 720)])
def test_support_skill_details_read_wide_slot_ten(cv_session, size):

    cv_session.ocr_service.set_server("CN")
    _load_cn_support_templates(cv_session)
    img = cv2.imread(os.path.join(SUPPORT_FIXTURES, "cn_skill_levels_6_10_10.png"))
    assert img is not None
    if size is not None:
        img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)

    try:
        result = cv_recognition._find_supports(
            cv_session.ocr_service,
            cv_session.store,
            img,
            cv_recognition.SUPPORT_LIST_REGION,
            "莱妮丝",
            ["混元一阵"],
            cv_recognition.SUPPORT_NAME_THRESHOLD,
            cv_recognition.SUPPORT_NP_THRESHOLD,
            cv_recognition.SUPPORT_ROW_PAIR_DY,
            True,
        )
        assert len(result["supports"]) == 1
        row = result["supports"][0]
        assert row["skillPanel"] == "owned"
        assert row["skillLevels"] == [6, 10, 10]
    finally:
        cv_session.ocr_service.set_server("JP")


def test_support_skill_details_use_full_row_for_name_only_fallback(cv_session):

    cv_session.ocr_service.set_server("CN")
    _load_cn_support_templates(cv_session)
    img = cv2.imread(os.path.join(SUPPORT_FIXTURES, "cn_skill_levels_10_10_10.png"))
    assert img is not None

    try:
        result = cv_recognition._find_supports(
            cv_session.ocr_service,
            cv_session.store,
            img,
            cv_recognition.SUPPORT_LIST_REGION,
            "伊什塔尔",
            ["山脉震撼明星之薪"],
            cv_recognition.SUPPORT_NAME_THRESHOLD,
            cv_recognition.SUPPORT_NP_THRESHOLD,
            cv_recognition.SUPPORT_ROW_PAIR_DY,
            True,
        )
        assert len(result["supports"]) == 1
        row = result["supports"][0]
        assert result["diagnostics"]["nameOnlyFallback"] is True
        assert row["skillPanel"] == "owned"
        assert row["skillLevels"] == [10, 10, 10]
    finally:
        cv_session.ocr_service.set_server("JP")


@pytest.mark.parametrize("size", [None, (1920, 1080), (1280, 720)])
def test_support_skill_details_classifies_short_owned_panel(cv_session, size):

    cv_session.ocr_service.set_server("CN")
    _load_cn_support_templates(cv_session)
    img = cv2.imread(os.path.join(SUPPORT_FIXTURES, "cn_skill_levels_1_10_1.png"))
    assert img is not None
    if size is not None:
        img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)

    try:
        result = cv_recognition._find_supports(
            cv_session.ocr_service,
            cv_session.store,
            img,
            cv_recognition.SUPPORT_LIST_REGION,
            "哈贝特洛特",
            ["为你纺织的时光之轮"],
            cv_recognition.SUPPORT_NAME_THRESHOLD,
            cv_recognition.SUPPORT_NP_THRESHOLD,
            cv_recognition.SUPPORT_ROW_PAIR_DY,
            True,
        )
        assert len(result["supports"]) == 1
        row = result["supports"][0]
        assert row["skillPanel"] == "owned"
        assert row["skillLevels"] == [1, 10, 1]
    finally:
        cv_session.ocr_service.set_server("JP")


def test_support_skill_details_owned_three_skills_from_score_anchor(cv_session):
    """Checks score-based anchoring on the cn_skill_levels_5_10_4 fixture.

    The previous fixed-x icon detector misidentified the small NP-grade
    triangle next to each icon as a fourth icon, so this servant came
    back with garbage skill levels. The score-anchor approach derives
    the three icon centres from the badge to its right via
    SUPPORT_SCORE_TO_SKILL_OFFSETS_OWNED, which makes the [5, 10, 4]
    read deterministic regardless of NP-grade arrows.
    """

    cv_session.ocr_service.set_server("CN")
    _load_cn_support_templates(cv_session)
    img = cv2.imread(os.path.join(SUPPORT_FIXTURES, "cn_skill_levels_5_10_4.png"))
    assert img is not None

    try:
        result = cv_recognition._find_supports(
            cv_session.ocr_service,
            cv_session.store,
            img,
            cv_recognition.SUPPORT_LIST_REGION,
            "伊斯坎达尔",
            ["王之军势"],
            cv_recognition.SUPPORT_NAME_THRESHOLD,
            cv_recognition.SUPPORT_NP_THRESHOLD,
            cv_recognition.SUPPORT_ROW_PAIR_DY,
            True,
        )
        assert len(result["supports"]) == 1
        row = result["supports"][0]
        assert row["skillPanel"] == "owned"
        assert row["skillLevels"] == [5, 10, 4]
        assert row["appendSkillLevels"] == []
    finally:
        cv_session.ocr_service.set_server("JP")


@pytest.mark.parametrize("size", [None, (1920, 1080), (1280, 720)])
def test_support_skill_details_append_five_skills_from_score_anchor(cv_session, size):
    """Checks the append panel on the cn_append_skill_levels_1_10_10_10_10 fixture.

    Iori's append row shows five icons of [1, 10, 10, 10, 10]. The
    score-anchor pipeline must (a) classify the row as `append` and
    (b) lay out five slots using the denser 0.029-pitch
    SUPPORT_SCORE_TO_SKILL_OFFSETS_APPEND offsets so the leftmost icon
    isn't read as the rarity card to its left.
    """

    cv_session.ocr_service.set_server("CN")
    _load_cn_support_templates(cv_session)
    img = cv2.imread(os.path.join(SUPPORT_FIXTURES, "cn_append_skill_levels_1_10_10_10_10.png"))
    assert img is not None
    if size is not None:
        img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)

    try:
        result = cv_recognition._find_supports(
            cv_session.ocr_service,
            cv_session.store,
            img,
            cv_recognition.SUPPORT_LIST_REGION,
            "宫本伊织",
            ["秘剑·比翼闪耀"],
            cv_recognition.SUPPORT_NAME_THRESHOLD,
            cv_recognition.SUPPORT_NP_THRESHOLD,
            cv_recognition.SUPPORT_ROW_PAIR_DY,
            True,
        )
        assert len(result["supports"]) == 1
        row = result["supports"][0]
        assert row["skillPanel"] == "append"
        assert row["skillLevels"] == []
        assert row["appendSkillLevels"] == [1, 10, 10, 10, 10]
    finally:
        cv_session.ocr_service.set_server("JP")


def test_support_find_score_anchors_locates_one_per_visible_row():
    """Anchor-helper smoke test: every fixture has either two or three
    visible support rows and the helper must surface a badge anchor for
    each, sitting inside the score strip with a roughly square bbox.
    """

    cases = [
        ("cn_skill_levels_5_10_4.png", 2),
        ("cn_append_skill_levels_1_10_10_10_10.png", 2),
        ("cn_skill_levels_2_10_5.png", 2),
        ("cn_skill_levels_6_10_6.png", 2),
        ("cn_skill_levels_10_10_10.png", 2),
        ("cn_skill_levels_1_10_1.png", 2),
    ]
    for fixture, min_anchors in cases:
        img = cv2.imread(os.path.join(SUPPORT_FIXTURES, fixture))
        assert img is not None, fixture
        anchors = cv_anchors._support_find_score_anchors(img)
        assert len(anchors) >= min_anchors, (fixture, anchors)
        for anchor in anchors:
            cx = anchor["x"] + anchor["w"] / 2.0
            strip = cv_anchors.SUPPORT_SCORE_STRIP_REGION
            assert strip["x"] <= cx <= strip["x"] + strip["w"], (fixture, anchor)
            assert cv_anchors.SUPPORT_SCORE_BBOX_MIN_W <= anchor["w"] <= cv_anchors.SUPPORT_SCORE_BBOX_MAX_W
            assert cv_anchors.SUPPORT_SCORE_BBOX_MIN_H <= anchor["h"] <= cv_anchors.SUPPORT_SCORE_BBOX_MAX_H
            aspect = anchor["w"] / anchor["h"]
            assert (
                cv_anchors.SUPPORT_SCORE_BBOX_MIN_ASPECT <= aspect <= cv_anchors.SUPPORT_SCORE_BBOX_MAX_ASPECT
            )


def test_support_score_text_parser_handles_ordinary_and_grand_values():

    assert cv_scores._support_parse_score_text("+40") == (40, None)
    assert cv_scores._support_parse_score_text("+14/+16") == (14, 16)
    assert cv_scores._support_parse_score_text("１４＋１６") == (14, 16)
    assert cv_scores._support_parse_score_text("+63/+16") == (None, None)
    assert cv_scores._support_parse_score_text("+62/+17") == (62, None)


def test_support_score_right_segment_takes_last_number():

    # The overlapping right crop can retain the tail of the ordinary score;
    # for ``3/+16`` the Grand value is the final number, not the first one.
    assert (
        cv_scores._support_parse_score_segment(
            "3/+16", cv_scores.SUPPORT_GRAND_STAR_MAP_SCORE_MAX, take_last=True
        )
        == 16
    )


@pytest.mark.parametrize(
    ("fixture", "expected"),
    [
        ("support/cn_score_40_62.png", [(40, None), (62, None)]),
        ("support/cn_score_62_1.png", [(62, None), (1, None)]),
    ],
)
def test_support_scores_read_concrete_cn_values(cv_session, fixture, expected):

    cv_session.ocr_service.set_server("CN")
    _load_cn_support_templates(cv_session)
    try:
        img = cv2.imread(os.path.join(SCREENSHOTS, fixture))
        assert img is not None, fixture
        anchors = cv_anchors._support_find_confirm_button_anchors(cv_session.store, img)
        scores = [
            (
                info["starMapScore"],
                info["grandStarMapScore"],
            )
            for info in (
                cv_scores._support_read_score_info(cv_session.ocr_service, img, anchor) for anchor in anchors
            )
            if info["starMapScore"] is not None
        ]
        assert scores[:2] == expected
    finally:
        cv_session.ocr_service.set_server("JP")


@pytest.mark.parametrize(
    ("fixture", "expected"),
    [
        ("support/jp_score_grand_14_16_62_16.png", [(14, 16), (62, 16)]),
        ("support/jp_score_grand_31_16_0_16.png", [(31, 16), (0, 16)]),
        ("support/jp_score_grand_9_15_5_8.png", [(9, 15), (5, 8)]),
    ],
)
def test_support_scores_read_both_grand_values_at_native_and_1080p(cv_session, fixture, expected):

    cv_session.ocr_service.set_server("JP")
    cv_session.store.load_templates(JP_TEMPLATES)
    img = cv2.imread(os.path.join(SCREENSHOTS, fixture))
    assert img is not None, fixture

    for frame in (
        img,
        cv2.resize(img, (1920, 1080), interpolation=cv2.INTER_AREA),
    ):
        anchors = cv_anchors._support_find_confirm_button_anchors(cv_session.store, frame)
        scores = [
            (
                info["starMapScore"],
                info["grandStarMapScore"],
            )
            for info in (
                cv_scores._support_read_score_info(cv_session.ocr_service, frame, anchor)
                for anchor in anchors
            )
            if info["starMapScore"] is not None
        ]
        assert scores[:2] == expected


def test_support_find_confirm_button_anchors_prefers_cn_template(cv_session):

    _load_cn_support_templates(cv_session)
    tmpl = cv_session.store.get_template(cv_anchors.SUPPORT_CONFIRM_BUTTON_TEMPLATE)
    assert tmpl is not None

    img = np.full((1440, 2560, 3), 96, dtype=np.uint8)
    for x, y in [(2178, 666), (2178, 1066)]:
        h, w = tmpl.shape[:2]
        img[y : y + h, x : x + w] = cv2.cvtColor(tmpl, cv2.COLOR_GRAY2BGR)

    anchors = cv_anchors._support_find_confirm_button_anchors(cv_session.store, img)
    assert len(anchors) == 2
    assert all(anchor["source"] == "buttonTemplate" for anchor in anchors)
    assert anchors[0]["score"] >= cv_anchors.SUPPORT_CONFIRM_BUTTON_TEMPLATE_THRESHOLD
    assert anchors[0]["x"] == pytest.approx(2178 / 2560)
    assert anchors[0]["y"] == pytest.approx(666 / 1440)


def test_find_supports_diagnostics_include_confirm_button_anchors(cv_session, monkeypatch):
    """`_find_supports` must surface every confirm-button anchor it
    detected in `diagnostics.confirmButtonAnchors`, even when the OCR
    layer returns no matches. The runner relies on this list to size
    its scroll swipe so the lowest visible button lands near the top
    of the next view — without it the runner falls back to a fixed
    delta that can push the bottom row off-screen.
    """

    _load_cn_support_templates(cv_session)
    tmpl = cv_session.store.get_template(cv_anchors.SUPPORT_CONFIRM_BUTTON_TEMPLATE)
    assert tmpl is not None

    img = np.full((1440, 2560, 3), 96, dtype=np.uint8)
    stamp_positions = [(2178, 666), (2178, 1066)]
    for x, y in stamp_positions:
        h, w = tmpl.shape[:2]
        img[y : y + h, x : x + w] = cv2.cvtColor(tmpl, cv2.COLOR_GRAY2BGR)

    # Force OCR off so we exercise the no-rows path (this is the path
    # the runner hits while scrolling for a yet-unseen servant).
    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: None)

    result = cv_recognition._find_supports(
        cv_session.ocr_service,
        cv_session.store,
        img,
        cv_recognition.SUPPORT_LIST_REGION,
        "アルトリア・キャスター",
        ["きみをいだく希望の星"],
        cv_recognition.SUPPORT_NAME_THRESHOLD,
        cv_recognition.SUPPORT_NP_THRESHOLD,
        cv_recognition.SUPPORT_ROW_PAIR_DY,
    )

    assert result["supports"] == []
    anchors = result["diagnostics"]["confirmButtonAnchors"]
    assert len(anchors) == 2
    # Sidecar reports anchors top-to-bottom.
    assert anchors[0]["y"] == pytest.approx(666 / 1440, abs=1e-6)
    assert anchors[1]["y"] == pytest.approx(1066 / 1440, abs=1e-6)
    assert anchors[0]["x"] == pytest.approx(2178 / 2560, abs=1e-6)


def test_find_supports_confirm_button_anchors_empty_when_no_buttons(cv_session, monkeypatch):

    _load_cn_support_templates(cv_session)
    img = np.full((1440, 2560, 3), 96, dtype=np.uint8)

    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: None)

    result = cv_recognition._find_supports(
        cv_session.ocr_service,
        cv_session.store,
        img,
        cv_recognition.SUPPORT_LIST_REGION,
        "アルトリア・キャスター",
        ["きみをいだく希望の星"],
        cv_recognition.SUPPORT_NAME_THRESHOLD,
        cv_recognition.SUPPORT_NP_THRESHOLD,
        cv_recognition.SUPPORT_ROW_PAIR_DY,
    )

    assert result["diagnostics"]["confirmButtonAnchors"] == []


def test_grand_badge_scores_fail_when_required_icon_is_missing(cv_session, monkeypatch):

    monkeypatch.setattr(cv_session.store, "templates", {})
    img = np.full((1440, 2560, 3), 96, dtype=np.uint8)
    anchors = [{"x": 0.85, "y": 0.43, "w": 0.07, "h": 0.06}]
    with pytest.raises(TemplateLoadError, match="icon_grand_craft_essence"):
        cv_grand._support_grand_badge_scores_per_anchor(cv_session.store, img, anchors)


def test_grand_badge_scores_empty_when_no_anchors(cv_session):
    """No confirm-button anchors → nothing to probe → empty list, and
    the aggregator must downgrade that to ``False`` so the runner
    records a "section exhausted" miss for this poll."""

    _load_cn_support_templates(cv_session)
    img = np.full((1440, 2560, 3), 96, dtype=np.uint8)
    scores = cv_grand._support_grand_badge_scores_per_anchor(cv_session.store, img, [])
    assert scores == []
    assert cv_grand._support_grand_section_visible_from_scores(scores) is False


@pytest.mark.skipif(
    not os.path.isdir(CN_TEMPLATES),
    reason="CN production templates dir not available",
)
def test_grand_badge_scores_hit_on_real_grand_support_capture(cv_session):
    """End-to-end: with the CN templates loaded and a real Grand
    support-select capture, at least one per-anchor score must clear
    the threshold. The fixture has three Grand rows (top one
    partial), so every detected button anchor should score high
    enough to flip its row to a hit."""

    fixture = os.path.join(SCREENSHOTS, "support/cn_grand_bond.png")
    if not os.path.isfile(fixture):
        pytest.skip("support/cn_grand_bond.png fixture not available")

    _load_cn_support_templates(cv_session)
    img = cv2.imread(fixture, cv2.IMREAD_COLOR)
    anchors = cv_anchors._support_find_confirm_button_anchors(cv_session.store, img)
    assert len(anchors) >= 2, anchors
    scores = cv_grand._support_grand_badge_scores_per_anchor(cv_session.store, img, anchors)
    assert scores is not None and len(scores) == len(anchors)
    hits = [s is not None and s >= cv_grand.SUPPORT_GRAND_BADGE_MATCH_THRESHOLD for s in scores]
    assert all(hits), scores
    assert cv_grand._support_grand_section_visible_from_scores(scores) is True


@pytest.mark.skipif(
    not os.path.isdir(CN_TEMPLATES),
    reason="CN production templates dir not available",
)
def test_grand_badge_scores_hit_on_1920x1080_downscale(cv_session):
    """Scale the reference icon to the 1920×1080 frame before matching."""

    fixture = os.path.join(SCREENSHOTS, "support/cn_grand_bond.png")
    if not os.path.isfile(fixture):
        pytest.skip("support/cn_grand_bond.png fixture not available")

    _load_cn_support_templates(cv_session)
    src = cv2.imread(fixture, cv2.IMREAD_COLOR)
    downscaled = cv2.resize(src, (1920, 1080), interpolation=cv2.INTER_AREA)
    anchors = cv_anchors._support_find_confirm_button_anchors(cv_session.store, downscaled)
    assert len(anchors) >= 2, anchors
    scores = cv_grand._support_grand_badge_scores_per_anchor(cv_session.store, downscaled, anchors)
    assert scores is not None and len(scores) == len(anchors)
    assert cv_grand._support_grand_section_visible_from_scores(scores) is True


@pytest.mark.skipif(
    not os.path.isdir(CN_TEMPLATES),
    reason="CN production templates dir not available",
)
def test_grand_badge_scores_miss_on_ordinary_support_capture(cv_session):
    """And the negative case: a regular non-Grand support-select page
    must NOT clear the per-anchor threshold. Every per-anchor score
    on this fixture sits well under 0.80; the aggregator must report
    ``False`` so the operator's overlay shows ✗ on every row."""

    fixture = os.path.join(SCREENSHOTS, "support/jp_select.png")
    if not os.path.isfile(fixture):
        pytest.skip("support/jp_select.png fixture not available")

    _load_cn_support_templates(cv_session)
    img = cv2.imread(fixture, cv2.IMREAD_COLOR)
    anchors = cv_anchors._support_find_confirm_button_anchors(cv_session.store, img)
    scores = cv_grand._support_grand_badge_scores_per_anchor(cv_session.store, img, anchors)
    assert scores is not None
    for s in scores:
        if s is not None:
            assert s < cv_grand.SUPPORT_GRAND_BADGE_MATCH_THRESHOLD, scores
    assert cv_grand._support_grand_section_visible_from_scores(scores) is False


@pytest.mark.skipif(
    not os.path.isdir(CN_TEMPLATES),
    reason="CN production templates dir not available",
)
def test_find_supports_surfaces_grand_section_diagnostics(cv_session, monkeypatch):
    """`_find_supports` must publish both ``isGrandSectionVisible``
    (the runner's aggregate signal) and ``grandIconAnchorScores``
    (the debug overlay's per-row breakdown). Pin both fields — the
    Rust serde / TS DTO mirror them by exact name."""

    fixture = os.path.join(SCREENSHOTS, "support/cn_grand_bond.png")
    if not os.path.isfile(fixture):
        pytest.skip("support/cn_grand_bond.png fixture not available")

    _load_cn_support_templates(cv_session)
    img = cv2.imread(fixture, cv2.IMREAD_COLOR)
    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: None)
    result = cv_recognition._find_supports(
        cv_session.ocr_service,
        cv_session.store,
        img,
        cv_recognition.SUPPORT_LIST_REGION,
        "アルトリア・キャスター",
        ["きみをいだく希望の星"],
        cv_recognition.SUPPORT_NAME_THRESHOLD,
        cv_recognition.SUPPORT_NP_THRESHOLD,
        cv_recognition.SUPPORT_ROW_PAIR_DY,
    )
    diag = result["diagnostics"]
    assert diag["isGrandSectionVisible"] is True
    anchors = diag["confirmButtonAnchors"]
    scores = diag["grandIconAnchorScores"]
    assert len(scores) == len(anchors), (scores, anchors)
    # At least one row must clear the threshold (the fixture is the
    # Grand-section capture). Per-row hits drive the overlay colour.
    hits = [s is not None and s >= cv_grand.SUPPORT_GRAND_BADGE_MATCH_THRESHOLD for s in scores]
    assert all(hits), scores


def test_support_skill_details_reads_merged_ten_contours_without_ocr(cv_session, monkeypatch):

    cv_session.ocr_service.set_server("CN")
    _load_cn_support_templates(cv_session)

    try:
        img = cv2.imread(os.path.join(SUPPORT_FIXTURES, "cn_skill_levels_10_10_10.png"))
        assert img is not None
        result = cv_recognition._find_supports(
            cv_session.ocr_service,
            cv_session.store,
            img,
            cv_recognition.SUPPORT_LIST_REGION,
            "伊什塔尔",
            ["山脉震撼明星之薪"],
            cv_recognition.SUPPORT_NAME_THRESHOLD,
            cv_recognition.SUPPORT_NP_THRESHOLD,
            cv_recognition.SUPPORT_ROW_PAIR_DY,
            True,
        )
        assert len(result["supports"]) == 1
        row = result["supports"][0]
        assert row["skillPanel"] == "owned"
        assert row["skillLevels"] == [10, 10, 10]
        assert row["appendSkillLevels"] == []

        get_ocr = cv_session.ocr_service.get_ocr
        monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: None)
        panel, skill_levels, append_levels = cv_skills._support_extract_skill_details(
            cv_session.store, img, row["rowRegion"]
        )
        monkeypatch.setattr(cv_session.ocr_service, "get_ocr", get_ocr)
        assert panel == "owned"
        assert skill_levels == [10, 10, 10]
        assert append_levels == []

    finally:
        cv_session.ocr_service.set_server("JP")


def _load_cn_support_select_assets(cv_session):
    shared = SERVERS / "shared"
    cn = SERVERS / "cn"
    cv_session.store.load_templates(str(shared / "templates"), key_prefix="shared")
    cv_session.store.load_templates(str(cn / "templates"), append=True)
    assert cv_session.settings.load_config(str(shared / "cv.json"))["ok"]
    assert cv_session.settings.load_config(str(cn / "cv.json"), merge=True)["ok"]


@pytest.mark.parametrize("width", (1920, 2560))
def test_cn_extra_class_filter_dialog_probe_hits_real_capture(cv_session, width):
    _load_cn_support_select_assets(cv_session)
    fixture = SCREENSHOTS / "support/cn_extra_class_filter.png"
    img = cv2.imread(str(fixture))
    assert img is not None
    if width != img.shape[1]:
        img = cv2.resize(
            img,
            (width, int(img.shape[0] * width / img.shape[1])),
            interpolation=cv2.INTER_CUBIC,
        )

    result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "SupportSelect",
        "dialog_extra_class_filter",
    )

    assert result["found"] is True
    assert result["score"] >= 0.98


@pytest.mark.parametrize("width", (1920, 2560))
def test_cn_extra_class_filter_dialog_probe_rejects_closed_support_page(cv_session, width):
    _load_cn_support_select_assets(cv_session)
    fixture = SCREENSHOTS / "support/cn_extra_class_filter_closed.png"
    img = cv2.imread(str(fixture))
    assert img is not None
    if width != img.shape[1]:
        img = cv2.resize(
            img,
            (width, int(img.shape[0] * width / img.shape[1])),
            interpolation=cv2.INTER_CUBIC,
        )

    result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "SupportSelect",
        "dialog_extra_class_filter",
    )

    assert result["found"] is False
    assert result["score"] < 0.2


def test_jp_orion_skill_levels_on_decoded_720p_row(cv_session):

    cv_session.ocr_service.set_server("JP")
    cv_session.store.load_templates(JP_TEMPLATES)
    image = cv2.imread(str(DATA_DIR / "stream/jp_orion_720.png"))
    row = {"y": 413 / 720 + cv_anchors.SUPPORT_CONFIRM_BUTTON_TO_ROW_TOP_DY}
    panel, owned, append, details = cv_skills._support_extract_skill_details_with_diagnostics(
        cv_session.store, image, row
    )
    assert (panel, owned, append) == ("owned", [10, 10, 10], [])
    assert all(detail["source"] and detail["score"] > 0 for detail in details)
    image[510:580, 800:985] = 0
    assert cv_skills._support_extract_skill_details(cv_session.store, image, row)[1] == [None] * 3


def test_support_confirm_button_rounding_does_not_pair_neighbor_or_clipped_row():

    row = {"y": 0.5 + cv_anchors.SUPPORT_CONFIRM_BUTTON_TO_ROW_TOP_DY}
    nearby = {"y": 0.5 + cv_anchors.SUPPORT_CONFIRM_BUTTON_ROW_MATCH_TOLERANCE + 0.4 / 720}
    neighbor = {"y": 0.78}
    pick = cv_anchors._pick_confirm_button_anchor_for_row
    shape = (720, 1280)
    assert pick([neighbor, nearby], row, shape) == nearby
    assert pick([nearby], row, (1080, 1920)) is None
    assert pick([neighbor], row, shape) is None
    assert pick([nearby], {"y": 0.98}, shape) is None
    assert pick([], row, shape) is None
