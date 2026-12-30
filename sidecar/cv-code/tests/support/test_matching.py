import os

import cv2
import mash_cv.support.names as cv_names
import mash_cv.support.recognition as cv_recognition
import mash_cv.support.row_text as cv_row_text
import mash_cv.support.skills as cv_skills
import numpy as np
import pytest

from ..cv_helpers import _load_cn_support_templates
from ..paths import JP_TEMPLATES, REPO_ROOT, SCREENSHOTS, SERVERS, SUPPORT_FIXTURES


def test_support_name_normalization_removes_ui_label_and_brackets():
    from mash_cv.support.names import _best_fuzzy_name, _normalize_support_name_text

    assert _normalize_support_name_text("从者尼草【圣诞】") == "尼草圣诞"
    score, matched_name = _best_fuzzy_name("从者尼草【圣诞】", ["尼莫〔圣诞〕"])
    assert score >= 0.7
    assert matched_name == "尼莫〔圣诞〕"


@pytest.mark.parametrize(
    "catalog, observed",
    [
        ("Ｕ－奥尔加玛丽", "从者 U一奥尔加玛丽"),
        ("Ｕ－オルガマリー", "サーヴァント Ｕ一オルガマリー"),
        ("Ｕ－オルガマリー", "Uーオルガマリー"),
        ("Ｕ－オルガマリー", "サーヴァントUーオルガマリー"),
        ("ＵＤＫ－巴格斯特", "從者 UDK一巴格斯特"),
        ("UDK-バーゲスト", "ＵＤＫ一バーゲスト"),
        ("UDK-バーゲスト", "ＵＤＫーバーゲスト"),
    ],
)
def test_catalog_hyphen_accepts_ocr_variants(catalog, observed):
    assert cv_names._best_fuzzy_name(observed, [catalog]) == (1, catalog)
    row = {"nameText": observed, "npText": ""}
    assert cv_names._variant_evidence(row, {"names": [catalog]}, .65) is True
    assert cv_names._variant_evidence(row, {"excludedNames": [catalog]}, .65) is False


@pytest.mark.parametrize(
    "catalog, observed",
    [
        ("Ｕ－奥尔加玛丽", "U奥一尔加玛丽"),
        ("Ｕ－奥尔加玛丽", "U一奥尔加玛"),
        ("Ｕ－奥尔加玛丽", "奥尔加玛丽"),
        ("Ｕ－オルガマリー", "Uオールガマリー"),
        ("Ｕ－オルガマリー", "Uーオルガマリ"),
        ("Ｕ－オルガマリー", "Uーオルガマリ一"),
        ("Ｕ－オルガマリー", "Uーーオルガマリー"),
        ("斋藤一", "斋藤"),
        ("鬼一法眼", "鬼法眼"),
        ("理查一世", "理查世"),
        ("メリュジーヌ", "メリュジ一ヌ"),
    ],
)
def test_catalog_hyphen_exception_does_not_change_other_characters(catalog, observed):
    row = {"nameText": observed, "npText": ""}
    assert cv_names._variant_evidence(row, {"names": [catalog]}, .65) is None
    assert cv_names._variant_evidence(row, {"excludedNames": [catalog]}, .65) is None
    assert cv_names._best_fuzzy_name(catalog, [catalog]) == (1, catalog)


def test_support_np_pairing_requires_distinct_lower_fragment():
    from mash_cv.support.names import _support_np_can_pair_with_name

    name = {
        "region": {"x": 0.28, "y": 0.20, "w": 0.12, "h": 0.04},
        "yc": 0.22,
    }
    same_fragment_np = {
        "region": dict(name["region"]),
        "yc": 0.22,
    }
    upper_fragment_np = {
        "region": {"x": 0.42, "y": 0.17, "w": 0.12, "h": 0.04},
        "yc": 0.19,
    }
    lower_fragment_np = {
        "region": {"x": 0.42, "y": 0.26, "w": 0.12, "h": 0.04},
        "yc": 0.28,
    }

    assert _support_np_can_pair_with_name(name, same_fragment_np) is False
    assert _support_np_can_pair_with_name(name, upper_fragment_np) is False
    assert _support_np_can_pair_with_name(name, lower_fragment_np) is True


def test_support_detail_extracts_np_level_from_row_fragments():
    from mash_cv.support.levels import _support_extract_np_level

    row_region = {"x": 0.177, "y": 0.32, "w": 0.466, "h": 0.12}
    assert _support_extract_np_level([], row_region, "为你纺织的时光之轮等级5") == 5
    assert _support_extract_np_level([], row_region, "第七聖典・断罪死 Lv.5") == 5
    assert _support_extract_np_level([], row_region, "第七聖典・断罪死ＬＶ.4") == 4
    assert _support_extract_np_level([], row_region, "第七聖典・断罪死Ｌ5") == 5

    fragments = [
        {
            "text": "雷天日光・祸音星落火流锤 等级2",
            "region": {"x": 0.25, "y": 0.39, "w": 0.25, "h": 0.04},
        }
    ]

    assert _support_extract_np_level(fragments, row_region) == 2


def test_support_np_level_parser_rejects_non_level_digits():
    from mash_cv.support.levels import _support_parse_np_level_text

    assert _support_parse_np_level_text("第七聖典・断罪死") is None
    assert _support_parse_np_level_text("第七聖典・断罪死 Lv.10") is None
    assert _support_parse_np_level_text("サーヴァント Lv.120") is None


@pytest.mark.parametrize(
    ("text", "expected"),
    [
        ("鎮第七聖典・断罪死Ly３", 3),
        ("覲　図叫え立てよ、我が憤怒Ｌy1Ａ", 1),
        ("すでに過ぎし人理の終ＬＶ,4", 4),
        ("絶技・八岐怒濤 L y, 5", 5),
        ("第七聖典・断罪死 Ly10", None),
        ("サーヴァント LV,120", None),
        ("サーヴァント Lv.100/100", None),
        ("第七聖典・断罪死 5", None),
        ("友情点 +25", None),
    ],
)
def test_support_np_level_parser_handles_observed_jp_ocr_errors(text, expected):
    from mash_cv.support.levels import _support_parse_np_level_text

    assert _support_parse_np_level_text(text) == expected


@pytest.mark.parametrize("size", [(2560, 1440), (1920, 1080)])
def test_support_np_levels_from_jp_screenshot_with_misread_lv(cv_session, size):

    cv_session.store.load_templates(
        os.path.join(REPO_ROOT, "src-tauri/resources/servers/shared/templates"),
        key_prefix="shared",
    )
    cv_session.store.load_templates(JP_TEMPLATES, append=True)
    img = cv2.imread(os.path.join(SCREENSHOTS, "support/jp_score_grand_31_16_0_16.png"))
    assert img is not None
    img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)

    result = cv_recognition._find_supports(
        cv_session.ocr_service,
        cv_session.store,
        img,
        cv_recognition.SUPPORT_LIST_REGION,
        "",
        [],
        cv_recognition.SUPPORT_NAME_THRESHOLD,
        cv_recognition.SUPPORT_NP_THRESHOLD,
        cv_recognition.SUPPORT_ROW_PAIR_DY,
        True,
        match_any_servant=True,
    )

    assert len(result["supports"]) >= 2
    assert [row["npLevel"] for row in result["supports"][:2]] == [3, 5]


@pytest.mark.parametrize(
    ("text", "expected"),
    [
        ("Lv.100/100", 100),
        ("Ｌｖ．９２／９２", 92),
        ("L. 90/90", 90),
        ("等级120/120", 120),
        ("Lv.120/120", 120),
        ("尊级120/120", 120),
        ("级120/120", 120),
        ("尊级１１９／１２０", 119),
        ("尊级120/120级", 120),
        ("120/120", 120),
        ("120", 120),
        (" 92 ", 92),
        ("121", None),
        ("121/121", None),
        ("2120/120", None),
        ("120/1200", None),
        ("0/120", None),
        ("友情点25", None),
        ("Lv.121/121", None),
    ],
)
def test_support_servant_level_parser_reads_current_level_and_caps_at_120(text, expected):
    from mash_cv.support.levels import _support_parse_servant_level_text

    assert _support_parse_servant_level_text(text) == expected


def test_support_detail_extracts_servant_level_above_portrait(cv_session):
    from mash_cv.support.levels import _support_extract_servant_level

    image = cv2.imread(str(SCREENSHOTS / "support/jp_select.png"))
    assert image is not None
    assert (
        _support_extract_servant_level(
            cv_session.ocr_service,
            image,
            {"x": 0.177, "y": 0.3909722222, "w": 0.466, "h": 0.0833333333},
        )
        == 100
    )
    assert (
        _support_extract_servant_level(
            cv_session.ocr_service,
            image,
            {"x": 0.177, "y": 0.66875, "w": 0.466, "h": 0.0833333333},
        )
        == 92
    )


@pytest.mark.parametrize("size", [(2560, 1440), (1920, 1080)])
def test_support_servant_level_from_cn_grand_screenshot_with_misread_prefix(cv_session, size):

    cv_session.ocr_service.set_server("CN")
    _load_cn_support_templates(cv_session)
    image = cv2.imread(os.path.join(SCREENSHOTS, "support/cn_grand_bond.png"))
    assert image is not None
    image = cv2.resize(image, size, interpolation=cv2.INTER_AREA)

    result = cv_recognition._find_supports(
        cv_session.ocr_service,
        cv_session.store,
        image,
        cv_recognition.SUPPORT_LIST_REGION,
        "宫本伊织",
        [],
        cv_recognition.SUPPORT_NAME_THRESHOLD,
        cv_recognition.SUPPORT_NP_THRESHOLD,
        cv_recognition.SUPPORT_ROW_PAIR_DY,
        include_support_details=True,
    )

    assert len(result["supports"]) == 1
    assert result["supports"][0]["servantLevel"] == 120


def test_support_skill_details_distinguish_owned_and_append_panels(cv_session, monkeypatch):

    img = np.zeros((1440, 2560, 3), dtype=np.uint8)
    row_region = {"x": 0.177, "y": 0.32, "w": 0.466, "h": 0.12}

    owned_slots = [
        {"x": 0.648, "y": 0.75, "w": 0.027, "h": 0.049},
        {"x": 0.683, "y": 0.75, "w": 0.027, "h": 0.049},
        {"x": 0.718, "y": 0.75, "w": 0.027, "h": 0.049},
    ]
    append_slots = [
        {"x": 0.648, "y": 0.75, "w": 0.027, "h": 0.049},
        {"x": 0.678, "y": 0.75, "w": 0.027, "h": 0.049},
        {"x": 0.707, "y": 0.75, "w": 0.027, "h": 0.049},
        {"x": 0.736, "y": 0.75, "w": 0.027, "h": 0.049},
        {"x": 0.766, "y": 0.75, "w": 0.027, "h": 0.049},
    ]

    def fake_read(_store, _img, region):
        level = [10, 10, 9, None, None][min(range(5), key=lambda i: abs(region["x"] - append_slots[i]["x"]))]
        return {"level": level, "score": 1.0, "source": "test", "region": region}

    monkeypatch.setattr(cv_skills, "_support_find_skill_slots", lambda _store, _img, _row: owned_slots)
    monkeypatch.setattr(cv_skills, "_support_read_skill_level_info", fake_read)
    panel, skill_levels, append_levels = cv_skills._support_extract_skill_details(
        cv_session.store, img, row_region
    )
    assert panel == "owned"
    assert skill_levels == [10, 10, 9]
    assert append_levels == []

    monkeypatch.setattr(cv_skills, "_support_find_skill_slots", lambda _store, _img, _row: append_slots)
    panel, skill_levels, append_levels = cv_skills._support_extract_skill_details(
        cv_session.store, img, row_region
    )
    assert panel == "append"
    assert skill_levels == []
    assert append_levels == [10, 10, 9, None, None]


def test_find_supports_matches_overwrite_name_alias_with_np_pair(cv_session, monkeypatch):

    img = np.zeros((1000, 1000, 3), dtype=np.uint8)
    box_name = [[100, 100], [240, 100], [240, 130], [100, 130]]
    box_np = [[120, 185], [340, 185], [340, 215], [120, 215]]

    def fake_ocr(_crop):
        return (
            [
                (box_name, "伟大的石像神", 0.98),
                (box_np, "肉弹啊明天再开始努力吧", 0.97),
            ],
            None,
        )

    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: fake_ocr)
    monkeypatch.setattr(cv_recognition, "_support_find_confirm_button_anchors", lambda _store, _img: [])
    monkeypatch.setattr(
        cv_recognition, "_support_grand_badge_scores_per_anchor", lambda _store, _img, _anchors: None
    )

    result = cv_recognition._find_supports(
        cv_session.ocr_service,
        cv_session.store,
        img,
        {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
        "吉娜可·加里吉利",
        ["肉弹啊，明天再开始努力吧"],
        0.7,
        0.7,
        0.2,
        expected_names=["吉娜可·加里吉利", "伟大的石像神"],
    )

    assert len(result["supports"]) == 1
    row = result["supports"][0]
    assert row["nameText"] == "伟大的石像神"
    assert row["nameMatchedName"] == "伟大的石像神"
    assert row["npMatchedName"] == "肉弹啊，明天再开始努力吧"
    assert result["diagnostics"]["nameCandidates"][0]["matchedName"] == "伟大的石像神"
    assert result["diagnostics"]["fragments"][0]["matchedName"] == "伟大的石像神"


def test_find_supports_uses_anchor_row_recognition_without_full_detector(cv_session, monkeypatch):

    class FakeOcr:
        def __call__(self, _crop):
            raise AssertionError("whole-list text detector should not run")

        def text_recognizer(self, crops):
            assert len(crops) == 3
            return [
                ("Lv.100/100", 0.99),
                ("阿尔托莉雅·Caster", 0.98),
                ("为你纺织的时光之轮等级5", 0.97),
            ], None

    img = np.zeros((1000, 1000, 3), dtype=np.uint8)
    img[281:397, 270:640] = (170, 140, 110)
    anchors = [{"x": 0.85, "y": 0.20, "w": 0.07, "h": 0.06}]
    ocr = FakeOcr()
    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: ocr)
    monkeypatch.setattr(cv_recognition, "_support_find_confirm_button_anchors", lambda _store, _img: anchors)
    monkeypatch.setattr(
        cv_recognition,
        "_support_grand_badge_scores_per_anchor",
        lambda _store, _img, _anchors: None,
    )

    result = cv_recognition._find_supports(
        cv_session.ocr_service,
        cv_session.store,
        img,
        cv_recognition.SUPPORT_LIST_REGION,
        "阿尔托莉雅·Caster",
        ["为你纺织的时光之轮"],
        cv_recognition.SUPPORT_NAME_THRESHOLD,
        cv_recognition.SUPPORT_NP_THRESHOLD,
        cv_recognition.SUPPORT_ROW_PAIR_DY,
    )

    assert len(result["supports"]) == 1
    assert result["supports"][0]["npText"].endswith("等级5")
    assert result["diagnostics"]["fragmentCount"] == 3


@pytest.mark.parametrize("size", [(1920, 1080), (2560, 1440)])
def test_find_supports_reads_grand_rows_with_and_without_friend_message(cv_session, size, monkeypatch):

    cv_session.ocr_service.set_server("CN")
    _load_cn_support_templates(cv_session)
    panels = cv2.imread(os.path.join(SUPPORT_FIXTURES, "cn_grand_text_panels.png"))
    assert panels is not None
    image = np.zeros((1080, 1920, 3), dtype=np.uint8)
    image[479:1005, 522:1772] = panels
    image = cv2.resize(image, size, interpolation=cv2.INTER_LINEAR)

    def unexpected_fallback(_ocr, _crop):
        pytest.fail("the two visible panels should both use the fast OCR path")

    monkeypatch.setattr(cv_recognition, "_support_full_list_ocr", unexpected_fallback)
    for name, np_level in (("雨之魔女梣", 5), ("救世主梣", 1)):
        result = cv_recognition._find_supports(
            cv_session.ocr_service,
            cv_session.store,
            image,
            cv_recognition.SUPPORT_LIST_REGION,
            name,
            ["圣剑遥远梦之遗痕"],
            cv_recognition.SUPPORT_NAME_THRESHOLD,
            cv_recognition.SUPPORT_NP_THRESHOLD,
            cv_recognition.SUPPORT_ROW_PAIR_DY,
            require_np_match=True,
        )
        assert len(result["supports"]) == 1, result["diagnostics"]
        row = result["supports"][0]
        assert cv_names._normalize_support_name_text(row["nameText"]) == name
        assert row["npText"].endswith(f"圣剑遥远梦之遗痕等级{np_level}")
        assert row["scoreAnchor"] is not None


@pytest.mark.parametrize(
    ("server", "shift", "name", "np_name"),
    [
        ("CN", 210, "雨之魔女梣", "圣剑遥远梦之遗痕"),
        ("JP", 225, "教えて！シエル先生", "第七聖典"),
    ],
)
def test_find_supports_keeps_fast_ocr_with_bottom_row_cut_off(
    cv_session, server, shift, name, np_name, monkeypatch
):

    cv_session.ocr_service.set_server(server)
    servers = SERVERS
    cv_session.store.load_templates(str(servers / "shared/templates"), key_prefix="shared")
    cv_session.store.load_templates(str(servers / server.lower() / "templates"), append=True)
    if server == "CN":
        panels = cv2.imread(os.path.join(SUPPORT_FIXTURES, "cn_grand_text_panels.png"))
        assert panels is not None
        image = np.zeros((1080, 1920, 3), dtype=np.uint8)
        image[479:1005, 522:1772] = panels
    else:
        image = cv2.imread(os.path.join(SCREENSHOTS, "support/jp_score_grand_9_15_5_8.png"))
        assert image is not None
        image = cv2.resize(image, (1920, 1080), interpolation=cv2.INTER_AREA)
    scrolled = np.zeros_like(image)
    scrolled[shift:] = image[:-shift]

    def unexpected_fallback(_ocr, _crop):
        pytest.fail("the complete upper row should use the fast OCR path")

    monkeypatch.setattr(cv_recognition, "_support_full_list_ocr", unexpected_fallback)
    result = cv_recognition._find_supports(
        cv_session.ocr_service,
        cv_session.store,
        scrolled,
        cv_recognition.SUPPORT_LIST_REGION,
        name,
        [np_name],
        cv_recognition.SUPPORT_NAME_THRESHOLD,
        cv_recognition.SUPPORT_NP_THRESHOLD,
        cv_recognition.SUPPORT_ROW_PAIR_DY,
        require_np_match=True,
    )
    anchors = result["diagnostics"]["confirmButtonAnchors"]
    assert len(anchors) == 2 and anchors[-1]["y"] > 0.9
    assert len(result["supports"]) == 1, result["diagnostics"]
    row = result["supports"][0]
    assert row["nameMatchedName"] == name
    assert row["npMatchedName"] == np_name
    assert row["scoreAnchor"]["y"] == anchors[0]["y"]


def test_support_text_right_trim_removes_blank_tail_but_keeps_final_glyph_padding():

    crop = np.full((60, 500, 3), 150, dtype=np.uint8)
    crop[10:50, 20:221] = 20

    trimmed = cv_row_text._support_trim_text_right(crop)

    assert 221 + 32 <= trimmed.shape[1] < crop.shape[1]
    assert np.array_equal(trimmed[:, :221], crop[:, :221])


def test_support_text_right_trim_keeps_uncertain_or_full_width_content():

    blank = np.full((60, 500, 3), 150, dtype=np.uint8)
    long_text = blank.copy()
    long_text[10:50, 20:495] = 20

    assert cv_row_text._support_trim_text_right(blank).shape == blank.shape
    assert cv_row_text._support_trim_text_right(long_text).shape == long_text.shape


@pytest.mark.parametrize("panel_visible", [True, False])
def test_find_supports_falls_back_to_full_list_ocr_after_anchor_miss(cv_session, monkeypatch, panel_visible):

    class FakeOcr:
        def __init__(self):
            self.full_list_calls = 0
            self.recognizer_calls = 0

        def __call__(self, _crop):
            self.full_list_calls += 1
            return (
                [
                    ([[100, 20], [240, 20], [240, 50], [100, 50]], "Target", 0.98),
                    ([[120, 90], [340, 90], [340, 120], [120, 120]], "Target NP", 0.97),
                ],
                None,
            )

        def text_recognizer(self, _crops):
            self.recognizer_calls += 1
            return [("unrelated", 0.98), ("still unrelated", 0.97)], None

    ocr = FakeOcr()
    img = np.zeros((1000, 1000, 3), dtype=np.uint8)
    if panel_visible:
        img[281:397, 270:640] = (170, 140, 110)
    anchors = [{"x": 0.85, "y": 0.20, "w": 0.07, "h": 0.06}]
    panel_probes = []
    probe_panel = cv_row_text._support_text_panel_position

    def count_panel_probe(image, anchor_y):
        panel_probes.append(anchor_y)
        return probe_panel(image, anchor_y)

    monkeypatch.setattr(cv_recognition, "_support_text_panel_position", count_panel_probe)
    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: ocr)
    monkeypatch.setattr(cv_recognition, "_support_find_confirm_button_anchors", lambda _store, _img: anchors)
    monkeypatch.setattr(
        cv_recognition,
        "_support_grand_badge_scores_per_anchor",
        lambda _store, _img, _anchors: None,
    )

    result = cv_recognition._find_supports(
        cv_session.ocr_service,
        cv_session.store,
        img,
        cv_recognition.SUPPORT_LIST_REGION,
        "Target",
        ["Target NP"],
        0.7,
        0.7,
        0.2,
        support_full_list_ocr_fallback=panel_visible,
    )

    assert len(result["supports"]) == 1
    assert ocr.full_list_calls == 1
    assert ocr.recognizer_calls == int(panel_visible)
    assert panel_probes == [anchors[0]["y"]]


def test_find_supports_name_only_fallback_uses_overwrite_name_alias(cv_session, monkeypatch):

    img = np.zeros((1000, 1000, 3), dtype=np.uint8)
    box_name = [[100, 100], [240, 100], [240, 130], [100, 130]]

    def fake_ocr(_crop):
        return ([(box_name, "大いなる石像神", 0.98)], None)

    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: fake_ocr)
    monkeypatch.setattr(cv_recognition, "_support_find_confirm_button_anchors", lambda _store, _img: [])
    monkeypatch.setattr(
        cv_recognition, "_support_grand_badge_scores_per_anchor", lambda _store, _img, _anchors: None
    )

    result = cv_recognition._find_supports(
        cv_session.ocr_service,
        cv_session.store,
        img,
        {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
        "ジナコ＝カリギリ",
        [],
        0.7,
        0.7,
        0.2,
        expected_names=["ジナコ＝カリギリ", "大いなる石像神"],
    )

    assert result["diagnostics"]["nameOnlyFallback"] is True
    assert len(result["supports"]) == 1
    assert result["supports"][0]["nameMatchedName"] == "大いなる石像神"


@pytest.mark.parametrize(
    ("observed_np", "should_match"),
    [
        ("王之书库", True),
        ("月所未知久远之光", False),
        (None, False),
    ],
)
def test_find_supports_requires_variant_np_for_same_name_siblings(
    cv_session, monkeypatch, observed_np, should_match
):

    img = np.zeros((1000, 1000, 3), dtype=np.uint8)
    box_name = [[100, 100], [260, 100], [260, 130], [100, 130]]
    box_np = [[120, 185], [340, 185], [340, 215], [120, 215]]

    def fake_ocr(_crop):
        fragments = [(box_name, "托勒密", 0.98)]
        if observed_np is not None:
            fragments.append((box_np, observed_np, 0.97))
        return (fragments, None)

    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: fake_ocr)
    monkeypatch.setattr(cv_recognition, "_support_find_confirm_button_anchors", lambda _store, _img: [])
    monkeypatch.setattr(
        cv_recognition, "_support_grand_badge_scores_per_anchor", lambda _store, _img, _anchors: None
    )

    result = cv_recognition._find_supports(
        cv_session.ocr_service,
        cv_session.store,
        img,
        {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
        "托勒密",
        ["王之书库"],
        0.7,
        0.7,
        0.2,
        expected_names=["托勒密"],
        require_np_match=True,
    )

    assert bool(result["supports"]) is should_match
    assert result["diagnostics"]["requireNpMatch"] is True
    assert result["diagnostics"]["nameOnlyFallback"] is False
    if not should_match:
        assert result["diagnostics"]["nameOnlyReason"] == "npMatchRequired"


@pytest.mark.parametrize(
    ("prefix", "dubai_names"),
    [
        ("从者：", ["ＢＢ迪拜", "ＢＢ宇宙", "黄金ＢＢ"]),
        ("從者：", ["ＢＢ杜拜", "ＢＢ宇宙", "黃金ＢＢ"]),
        ("サーヴァント", ["ＢＢドバイ", "ＢＢコスモ", "ゴールデンＢＢ"]),
    ],
)
def test_bb_shared_np_selects_only_the_requested_name(cv_session, monkeypatch, prefix, dubai_names):
    image = np.zeros((1000, 1000, 3), dtype=np.uint8)
    monkeypatch.setattr(cv_recognition, "_support_find_confirm_button_anchors", lambda *_: [])

    def line(y, text):
        return ([[100, y], [340, y], [340, y + 30], [100, y + 30]], text, .98)

    # Put each Dubai ascension above the short name. The runner picks the
    # first match, and both rows pass the mandatory NP check.
    short_name = prefix + "ＢＢ"
    for alias in dubai_names:
        long_name = prefix + alias.replace("ＢＢ", "BB")
        raw = [
            line(100, long_name), line(155, "Ｃ.Ｃ.Ｃ. 等级5"),
            line(400, short_name), line(455, "C.C.C. Lv.1"),
        ]
        monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: lambda _: (raw, None))
        for expected, excluded, observed in [
            (["BB"], dubai_names, short_name),
            (dubai_names, ["BB"], long_name),
        ]:
            result = cv_recognition._find_supports(
                cv_session.ocr_service, cv_session.store, image,
                {"x": 0, "y": 0, "w": 1, "h": 1},
                expected[-1], ["Ｃ.Ｃ.Ｃ."],
                cv_recognition.SUPPORT_NAME_THRESHOLD, cv_recognition.SUPPORT_NP_THRESHOLD,
                cv_recognition.SUPPORT_ROW_PAIR_DY,
                expected_names=expected, excluded_names=excluded, require_np_match=True,
            )
            assert [row["nameText"] for row in result["supports"]] == [observed]


@pytest.mark.parametrize("text", ["BB迪", "BB宇", "金ＢＢ", "BB宇亩"])
def test_short_bb_substring_does_not_override_stronger_full_name(text):
    dubai = ["ＢＢ迪拜", "ＢＢ宇宙", "黄金ＢＢ"]
    for expected, excluded, reject in [(["BB"], dubai, True), (dubai, ["BB"], False)]:
        score, match = cv_names._best_fuzzy_name(text, expected)
        assert score >= cv_recognition.SUPPORT_NAME_THRESHOLD
        assert cv_names._name_matches_excluded_variant(text, match, score, excluded)[0] is reject


@pytest.mark.parametrize("size", [(1280, 720), (1920, 1080), (2560, 1440)])
@pytest.mark.parametrize(
    ("name", "np_text", "match"),
    [
        ("BB", "C.C.C.等级5", True),
        ("B8", "C.C.C.等级5", True),
        ("BB", "000等级5", True),
        ("", "", True),
        ("ＢＢ迪拜", "C.C.C.等级5", False),
        ("从者 BB宇宙", "", False),
        ("黄金ＢＢ", "", False),
    ],
)
def test_summer_bb_third_ascension_costume_survives_short_ocr_misses(
    cv_session, monkeypatch, size, name, np_text, match
):
    # Costume 2300240 (小恶魔柔嫩肌肤·第三再临) below a Dubai row read as plain BB.
    costume = str(SUPPORT_FIXTURES / "face_servant_220_2300240.png")
    dubai = str(SUPPORT_FIXTURES / "face_servant_421_1.png")
    image = cv2.imread(str(SUPPORT_FIXTURES / "cn_skill_levels_6_10_6.png"))
    for path, top in [(dubai, 300), (costume, 600)]:
        image[top:top + 189, 77:313] = cv2.resize(cv2.imread(path), (236, 236))[:189]
    image = cv2.resize(image, size, interpolation=cv2.INTER_AREA)
    _load_cn_support_templates(cv_session)

    class Ocr:
        def text_recognizer(self, crops):
            labels = ["Lv.100/100", "BB", "C.C.C.等级1", "Lv.100/100", name, np_text]
            return [(text, .98) for text in labels], None

    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", Ocr)
    result = cv_recognition._find_supports(
        cv_session.ocr_service, cv_session.store, image, cv_recognition.SUPPORT_LIST_REGION,
        "BB", ["C.C.C."], cv_recognition.SUPPORT_NAME_THRESHOLD, cv_recognition.SUPPORT_NP_THRESHOLD,
        cv_recognition.SUPPORT_ROW_PAIR_DY, require_np_match=True, excluded_names=["ＢＢ迪拜", "ＢＢ宇宙", "黄金ＢＢ"],
        support_faces={"expected": [costume], "excluded": [dubai], "competitorSizes": [1]},
    )
    if not match:
        assert result["supports"] == []
        return
    row, = result["supports"]
    assert row["scoreAnchor"]["y"] == pytest.approx(619 / 1080, abs=.003)
    assert row["nameText"] == name and row["npText"] == np_text
    assert row["nameScore"] == (1 if name == "BB" else .5 if name else 0)
    assert row["npScore"] == (1 if np_text.startswith("C.C.C.") else 0)


@pytest.mark.parametrize(
    ("target_name", "excluded_name", "observed_name", "should_match"),
    [
        ("Ｕ－奥尔加玛丽", "奥尔加玛丽·阿尼姆斯菲亚", "Ｕ－奥尔加玛丽", True),
        ("Ｕ－奥尔加玛丽", "奥尔加玛丽·阿尼姆斯菲亚", "奥尔加玛丽·阿尼姆斯菲亚", False),
        ("Ｕ－奥尔加玛丽", "奥尔加玛丽·阿尼姆斯菲亚", "奥尔加玛丽", False),
        ("Ｕ－オルガマリー", "オルガマリー・アニムスフィア", "Ｕ－オルガマリー", True),
        ("Ｕ－オルガマリー", "オルガマリー・アニムスフィア", "オルガマリー・アニムスフィア", False),
        ("Ｕ－オルガマリー", "オルガマリー・アニムスフィア", "オルガマリー", False),
    ],
)
def test_find_supports_distinguishes_sibling_servant_variants(
    cv_session,
    monkeypatch,
    target_name,
    excluded_name,
    observed_name,
    should_match,
):

    img = np.zeros((1000, 1000, 3), dtype=np.uint8)
    box_name = [[100, 100], [340, 100], [340, 130], [100, 130]]

    def fake_ocr(_crop):
        return ([(box_name, observed_name, 0.98)], None)

    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: fake_ocr)
    monkeypatch.setattr(cv_recognition, "_support_find_confirm_button_anchors", lambda _store, _img: [])
    monkeypatch.setattr(
        cv_recognition, "_support_grand_badge_scores_per_anchor", lambda _store, _img, _anchors: None
    )

    result = cv_recognition._find_supports(
        cv_session.ocr_service,
        cv_session.store,
        img,
        {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
        target_name,
        [],
        0.65,
        0.7,
        0.2,
        expected_names=[target_name],
        excluded_names=[excluded_name],
    )

    assert bool(result["supports"]) is should_match
    assert result["diagnostics"]["fragments"][0]["excludedVariant"] is (not should_match)
