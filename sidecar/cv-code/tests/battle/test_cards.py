import os

import cv2
import mash_cv.battle.cards as cv_cards
import mash_cv.battle.faces as cv_faces
import mash_cv.core.geometry as cv_geometry
import mash_cv.core.matching as cv_matching
import mash_cv.detection.elements as cv_elements
import numpy as np
import pytest
from mash_cv.core.templates import TemplateLoadError

from ..cv_helpers import _gradient_patch, _make_bgr_image
from ..paths import CN_TEMPLATES, JP_TEMPLATES, REPO_ROOT, SCREENSHOTS, SERVANT_ASSETS


@pytest.mark.parametrize(
    "template_key",
    (
        "shared/battle/command_seal_a",
        "shared/battle/command_seal_b",
        "shared/battle/command_seal_q",
        "shared/battle/command_sleep",
        "shared/battle/command_stun",
    ),
)
@pytest.mark.parametrize("size", ((2560, 1440), (1920, 1080)))
def test_command_card_stun_templates_mark_only_the_matching_slot(cv_session, template_key, size):
    """Shared unable-to-act templates work at both reference resolutions."""

    shared_templates = os.path.join(REPO_ROOT, "src-tauri", "resources", "servers", "shared", "templates")
    assert cv_session.store.load_templates(shared_templates, key_prefix="shared")["ok"] is True
    assert template_key in cv_session.store.templates

    cv_session.store.load_templates(JP_TEMPLATES, append=True)
    width, height = size
    img = _make_bgr_image(width, height)
    slot_px = cv_geometry._slot_to_pixels(cv_cards.DEFAULT_COMMAND_CARD_SLOTS[2], width, height)
    bbox = cv_cards._command_card_stun_region_bbox(slot_px, width, height)
    x, y, region_w, region_h = bbox
    tmpl = cv_session.store.scale_static_template_for_image(
        cv_session.store.templates[template_key], img, template_key
    )
    template_scale = cv_matching.COMMAND_CARD_STATUS_TEMPLATE_SCALES.get(template_key, 1.0)
    if template_scale != 1.0:
        tmpl = cv2.resize(
            tmpl,
            (
                round(tmpl.shape[1] * template_scale),
                round(tmpl.shape[0] * template_scale),
            ),
            interpolation=cv2.INTER_CUBIC,
        )
    tmpl_h, tmpl_w = tmpl.shape[:2]
    assert tmpl_w <= region_w and tmpl_h <= region_h
    left = x + (region_w - tmpl_w) // 2
    top = y + (region_h - tmpl_h) // 2
    img[top : top + tmpl_h, left : left + tmpl_w] = cv2.cvtColor(tmpl, cv2.COLOR_GRAY2BGR)

    result = cv_cards._find_command_cards(
        cv_session.store, img, list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS), [], None
    )

    assert [card["isStunned"] for card in result["cards"]] == [
        False,
        False,
        True,
        False,
        False,
    ]


def test_command_cards_fail_when_required_color_templates_are_unavailable(cv_session):
    cv_session.store.load_templates(JP_TEMPLATES)
    img = _make_bgr_image(2560, 1440)
    with pytest.raises(TemplateLoadError, match="shared/battle/command_icon_"):
        cv_cards._find_command_cards(
            cv_session.store, img, list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS), [], None
        )


def test_command_cards_fail_when_required_status_templates_are_unavailable(cv_session):

    cv_session.store.load_templates(JP_TEMPLATES)
    cv_session.store.load_templates(
        os.path.join(REPO_ROOT, "src-tauri", "resources", "servers", "shared", "templates"),
        append=True,
        key_prefix="shared",
    )
    cv_cards._ensure_icon_color_sigs(cv_session.store)
    for key in cv_cards.COMMAND_CARD_STUN_TEMPLATE_KEYS:
        cv_session.store.templates.pop(key, None)
    cv_session.store.template_dirs.clear()
    with pytest.raises(TemplateLoadError, match="shared/battle"):
        cv_cards._find_command_cards(
            cv_session.store, _make_bgr_image(2560, 1440), list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS), [], None
        )


def test_stunned_command_cards_skip_servant_identification(cv_session, monkeypatch, tmp_path):
    """Unable-to-act cards do not need an owner and must not trigger retries."""

    cv_session.store.load_templates(JP_TEMPLATES, append=True)
    cv_session.store.load_templates(
        os.path.join(REPO_ROOT, "src-tauri", "resources", "servers", "shared", "templates"),
        append=True,
        key_prefix="shared",
    )
    img = _make_bgr_image(1920, 1080)
    identified_slots = []

    monkeypatch.setattr(
        cv_cards,
        "_command_card_is_stunned",
        lambda _store, _img, region: region["x"] < 0.2,
    )

    def identify(_store, _gray, slot_px, _servant_ids, _assets_dir, _threshold):
        identified_slots.append(slot_px)
        return {"servantId": 1, "ascension": 1, "faceScore": 1.0}

    monkeypatch.setattr(cv_cards, "_identify_servant_in_slot", identify)

    result = cv_cards._find_command_cards(
        cv_session.store,
        img,
        list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
        [1],
        str(tmp_path),
    )

    assert result["cards"][0]["isStunned"] is True
    assert "servantId" not in result["cards"][0]
    assert len(identified_slots) == 4
    assert [card.get("servantId") for card in result["cards"][1:]] == [1, 1, 1, 1]


@pytest.mark.parametrize(
    ("fixture_name", "expected_stunned"),
    (
        ("battle/cards/cn_command_seal.png", [False, True, False, True, False]),
        ("battle/cards/cn_command_sleep.png", [True, True, False, True, False]),
    ),
)
def test_detects_cn_command_card_unable_to_act_markers(cv_session, fixture_name, expected_stunned):
    """Resource-extracted unable-to-act icons match real CN card overlays."""
    shared_templates = os.path.join(REPO_ROOT, "src-tauri", "resources", "servers", "shared", "templates")
    assert cv_session.store.load_templates(shared_templates, key_prefix="shared")["ok"] is True
    assert cv_session.store.load_templates(CN_TEMPLATES, append=True)["ok"] is True
    img = cv2.imread(os.path.join(SCREENSHOTS, fixture_name))
    assert img is not None

    result = cv_cards._find_command_cards(
        cv_session.store, img, list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS), [], None
    )

    assert [card["isStunned"] for card in result["cards"]] == expected_stunned


def test_cn_stun_template_marks_the_stunned_card_not_the_sleep_template(cv_session):
    """The combined fixture pins the distinct stun icon on the second card."""

    shared_templates = os.path.join(REPO_ROOT, "src-tauri", "resources", "servers", "shared", "templates")
    assert cv_session.store.load_templates(shared_templates, key_prefix="shared")["ok"] is True
    img = cv2.imread(os.path.join(SCREENSHOTS, "battle/cards/cn_command_sleep.png"))
    assert img is not None

    height, width = img.shape[:2]
    slot = 1  # C2 in the screenshot, displaying the yellow stun marker.
    slot_px = cv_geometry._slot_to_pixels(cv_cards.DEFAULT_COMMAND_CARD_SLOTS[slot], width, height)
    region = cv_geometry._norm_rect_from_pixels(
        cv_cards._command_card_stun_region_bbox(
            slot_px,
            width,
            height,
            cv_cards.COMMAND_CARD_SUBREGION_X_OFFSETS[slot],
        ),
        width,
        height,
    )

    def marker_found(template_key):
        return cv_session.store.score_template_region(
            img,
            cv_session.store.templates[template_key],
            region,
            cv_cards.COMMAND_CARD_STUN_THRESHOLD,
            template_key=template_key,
            template_scale=cv_matching.COMMAND_CARD_STATUS_TEMPLATE_SCALES.get(template_key, 1.0),
        )["found"]

    assert marker_found("shared/battle/command_stun") is True
    assert marker_found("shared/battle/command_sleep") is False


@pytest.mark.parametrize("server", ("cn", "jp"))
@pytest.mark.parametrize("width", (1920, 2560))
def test_cannot_use_np_dialog_matches_shared_close_button(cv_session, server, width):
    shared = os.path.join(REPO_ROOT, "src-tauri", "resources", "servers", "shared")
    server_root = os.path.join(REPO_ROOT, "src-tauri", "resources", "servers", server)
    assert (
        cv_session.store.load_templates(os.path.join(shared, "templates"), key_prefix="shared")["ok"] is True
    )
    assert cv_session.settings.load_config(os.path.join(shared, "cv.json"))["ok"] is True
    assert cv_session.settings.load_config(os.path.join(server_root, "cv.json"), merge=True)["ok"] is True

    img = cv2.imread(os.path.join(SCREENSHOTS, "battle/np/cn_cannot_use_np.png"))
    assert img is not None
    if img.shape[1] != width:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))

    result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "Attack",
        "cannot_use_np_close_button",
    )

    assert result["found"] is True
    assert result["score"] >= 0.99

    normal_img = cv2.imread(os.path.join(SCREENSHOTS, "battle/cards/cn_command_no_np.jpg"))
    assert normal_img is not None
    if normal_img.shape[1] != width:
        normal_img = cv2.resize(
            normal_img,
            (width, int(normal_img.shape[0] * width / normal_img.shape[1])),
        )
    normal_result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        normal_img,
        "Attack",
        "cannot_use_np_close_button",
    )

    assert normal_result["found"] is False


@pytest.mark.skipif(
    not os.path.isdir(JP_TEMPLATES),
    reason="production templates dir not available",
)
class TestFindCommandCards:
    """Exercise the command-card detector against real attack-screen
    captures. We use the *production* templates (RGBA with alpha masks)
    because the alpha channel is critical for icon matching."""

    def _load(self, cv_session):
        shared_templates = os.path.join(
            REPO_ROOT, "src-tauri", "resources", "servers", "shared", "templates"
        )
        result = cv_session.store.load_templates(shared_templates, key_prefix="shared")
        cv_session.store.load_templates(JP_TEMPLATES, append=True)
        assert result["ok"] is True
        for suit in ("a", "b", "q"):
            assert f"shared/battle/command_icon_{suit}" in cv_session.store.templates

    def test_returns_empty_when_no_regions(self, cv_session):
        self._load(cv_session)
        img = _make_bgr_image(2560, 1440)
        result = cv_cards._find_command_cards(cv_session.store, img, [], [], None)
        assert result == {"cards": []}

    def test_blank_image_returns_one_record_per_slot(self, cv_session):
        """A blank image still produces one card record per slot — the
        slots are fixed positions, suit/face just won't populate cleanly."""
        self._load(cv_session)
        img = _make_bgr_image(2560, 1440)
        result = cv_cards._find_command_cards(
            cv_session.store, img, list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS), [], None
        )
        assert len(result["cards"]) == 5
        for slot, c in enumerate(result["cards"]):
            assert c["slot"] == slot
            assert "cardRegion" in c
            assert "faceRegion" in c
            assert "servantId" not in c

    @pytest.mark.parametrize("size", [None, (1280, 720), (1600, 896)])
    def test_detects_five_cards_in_battle_command(self, cv_session, size):
        self._load(cv_session)
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/cards/jp_command.png"))
        assert img is not None
        if size:
            img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)

        result = cv_cards._find_command_cards(
            cv_session.store, img, list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS), [], None
        )
        cards = result["cards"]
        assert len(cards) == 5

        # Slot order is preserved (left-to-right by construction of the
        # default slot list).
        xs = [c["x"] for c in cards]
        assert xs == sorted(xs)
        assert xs[0] < 0.20
        assert xs[-1] > 0.80

        # All five tap points live in the same horizontal band.
        ys = [c["y"] for c in cards]
        assert max(ys) - min(ys) < 0.06

        for slot, c in enumerate(cards):
            assert c["slot"] == slot
            # Suit must be classified for every visible card; the cosine-
            # similarity score is bounded but rarely exceeds 0.999.
            assert c["suit"] in ("a", "b", "q")
            assert -1.0 <= c["iconScore"] <= 1.0
            assert c["iconScore"] > 0.5
            for key in ("cardRegion", "iconRegion", "faceRegion"):
                box = c[key]
                assert 0.0 <= box["x"] < 1.0
                assert 0.0 <= box["y"] < 1.0
                assert 0.0 < box["w"] <= 1.0
                assert 0.0 < box["h"] <= 1.0
            # The sample bboxes sit inside the calibrated command-card slot.
            card = c["cardRegion"]
            icon = c["iconRegion"]
            face = c["faceRegion"]
            assert face["y"] < icon["y"]
            for child in (icon, face):
                assert child["x"] >= card["x"] - 1e-6
                assert child["x"] + child["w"] <= card["x"] + card["w"] + 1e-6

            # Three per-digit crit ROIs (hundreds, tens, ones), each
            # sitting strictly above the face region and inside the slot.
            crit_regions = c["critDigitRegions"]
            assert len(crit_regions) == 3
            prev_right = card["x"] - 1e-6
            for crit in crit_regions:
                assert 0.0 <= crit["x"] < 1.0
                assert 0.0 <= crit["y"] < 1.0
                assert 0.0 < crit["w"] <= 1.0
                assert 0.0 < crit["h"] <= 1.0
                assert crit["x"] >= card["x"] - 1e-6
                assert crit["x"] + crit["w"] <= card["x"] + card["w"] + 1e-6
                assert crit["y"] < face["y"]
                # Slots are laid out left-to-right and non-overlapping.
                assert crit["x"] >= prev_right - 1e-6
                prev_right = crit["x"] + crit["w"]
            assert "servantId" not in c

    def test_servant_identification_skipped_without_assets_dir(self, cv_session):
        self._load(cv_session)
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/cards/jp_command.png"))
        result = cv_cards._find_command_cards(
            cv_session.store, img, list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS), [284], None
        )
        for c in result["cards"]:
            assert "servantId" not in c

    def test_servant_identification_skipped_when_id_folder_missing(self, cv_session, tmp_path):
        self._load(cv_session)
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/cards/jp_command.png"))
        result = cv_cards._find_command_cards(
            cv_session.store,
            img,
            list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
            [99999],
            str(tmp_path),
        )
        for c in result["cards"]:
            assert "servantId" not in c

    def test_detects_command_card_support_icon_in_slot(self, cv_session):
        self._load(cv_session)

        img = _make_bgr_image(1920, 1080)
        tmpl = _gradient_patch(18)
        cv_session.store.templates["battle/icon_support"] = tmpl
        rendered_tmpl = cv_cards._resize_command_card_support_template(tmpl, img)

        slot_px = cv_geometry._slot_to_pixels(
            cv_cards.DEFAULT_COMMAND_CARD_SLOTS[1], img.shape[1], img.shape[0]
        )
        bx, by, bw, bh = cv_cards._command_card_support_icon_region_bbox(slot_px, img.shape[1], img.shape[0])
        th, tw = rendered_tmpl.shape[:2]
        img[by : by + th, bx : bx + tw] = cv2.merge([rendered_tmpl, rendered_tmpl, rendered_tmpl])

        result = cv_cards._find_command_cards(
            cv_session.store,
            img,
            list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
            [],
            None,
        )
        cards = result["cards"]

        assert cards[1]["isSupport"] is True
        assert cards[1]["supportIconScore"] >= 0.99
        assert cards[1]["supportIconRegion"] is not None
        assert all(card["isSupport"] is False for idx, card in enumerate(cards) if idx != 1)

    def test_command_card_support_template_size_tracks_frame_resolution(self):

        tmpl = _gradient_patch(18)

        at_1080p = cv_cards._resize_command_card_support_template(tmpl, _make_bgr_image(1920, 1080))
        at_1440p = cv_cards._resize_command_card_support_template(tmpl, _make_bgr_image(2560, 1440))

        assert at_1080p.shape == (36, 50)
        assert at_1440p.shape == (48, 67)

    def test_reports_support_icon_region_even_when_match_misses(self, cv_session):
        self._load(cv_session)
        img = _make_bgr_image(2560, 1440)
        cv_session.store.templates["battle/icon_support"] = _gradient_patch(18)

        result = cv_cards._find_command_cards(
            cv_session.store,
            img,
            list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
            [],
            None,
        )
        card = result["cards"][1]

        assert card["isSupport"] is False
        assert "supportIconScore" in card
        assert card["supportIconRegion"] is not None

    @pytest.mark.skipif(
        not os.path.isdir(SERVANT_ASSETS),
        reason="production servants assets dir not available",
    )
    def test_identifies_morgan_team_from_real_assets(self, cv_session):
        """End-to-end identification on a real CN-server attack-screen
        capture. The on-screen team is アーラシュ (id=16) + 諸葛孔明
        (id=37) + モルガン (id=309), drawn 1 own + 4 support cards. With
        the project's three ids fed in as candidates, the matcher
        identifies アーラシュ at slot 0, 諸葛孔明 at slot 1, and the
        three モルガン support cards at slots 2/3/4 — pinning these
        saves us from silently regressing the face-cropping / threshold
        code paths.
        """
        self._load(cv_session)
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/cards/jp_command_morgan.png"))
        assert img is not None, "battle/cards/jp_command_morgan.png fixture missing"

        result = cv_cards._find_command_cards(
            cv_session.store,
            img,
            list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
            [16, 37, 309],
            SERVANT_ASSETS,
        )
        cards = result["cards"]
        assert len(cards) == 5

        # Suit detection is independent of face matching and must work
        # for every card regardless of identification outcome.
        suits = [c.get("suit") for c in cards]
        assert suits == ["b", "b", "a", "b", "b"], suits
        for c in cards:
            assert c.get("iconScore", 0.0) > 0.95

        assert [c.get("servantId") for c in cards] == [16, 37, 309, 309, 309]
        assert min(c.get("faceScore", 0.0) for c in cards) > 0.8

    @pytest.mark.skipif(
        not os.path.isdir(CN_TEMPLATES) or not os.path.isdir(SERVANT_ASSETS),
        reason="production CN templates or servants assets dir not available",
    )
    def test_identifies_cn_no_np_attack_screen_from_real_assets(self, cv_session):
        """Regression for a CN attack screen where transparent portrait
        corners used to suppress Arash/Habetrot face scores."""
        shared_templates = os.path.join(
            REPO_ROOT, "src-tauri", "resources", "servers", "shared", "templates"
        )
        assert cv_session.store.load_templates(shared_templates, key_prefix="shared")["ok"] is True
        result = cv_session.store.load_templates(CN_TEMPLATES, append=True)
        assert result["ok"] is True
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/cards/cn_command_no_np.jpg"))
        assert img is not None, "battle/cards/cn_command_no_np.jpg fixture missing"

        result = cv_cards._find_command_cards(
            cv_session.store,
            img,
            list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
            [16, 315, 284],
            SERVANT_ASSETS,
        )
        cards = result["cards"]
        assert len(cards) == 5
        assert [c.get("suit") for c in cards] == ["a", "q", "a", "q", "q"]
        assert [c.get("servantId") for c in cards] == [16, 315, 284, 284, 16]
        assert min(c.get("faceScore", 0.0) for c in cards) > 0.6

    @pytest.mark.skipif(
        not os.path.isdir(CN_TEMPLATES) or not os.path.isdir(SERVANT_ASSETS),
        reason="production CN templates or servants assets dir not available",
    )
    def test_identifies_merlin_card_with_top_buff_occlusion(self, cv_session):
        """Regression for Merlin's command card when the upper portrait is
        covered by buff icons and NP/card text. The fallback crop matches
        the middle face band instead of lowering the global threshold."""
        shared_templates = os.path.join(
            REPO_ROOT, "src-tauri", "resources", "servers", "shared", "templates"
        )
        assert cv_session.store.load_templates(shared_templates, key_prefix="shared")["ok"] is True
        result = cv_session.store.load_templates(CN_TEMPLATES, append=True)
        assert result["ok"] is True
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/cards/cn_command_merlin_buff.png"))
        assert img is not None, "battle/cards/cn_command_merlin_buff.png fixture missing"

        result = cv_cards._find_command_cards(
            cv_session.store,
            img,
            list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
            [37, 150, 309],
            SERVANT_ASSETS,
        )
        cards = result["cards"]
        assert len(cards) == 5
        assert [c.get("suit") for c in cards] == ["q", "a", "q", "a", "a"]
        assert [c.get("servantId") for c in cards] == [37, 37, 150, 309, 37]
        assert cards[2]["ascension"] == 500840
        assert cards[2]["faceScore"] > 0.8

    @pytest.mark.skipif(
        not os.path.isdir(CN_TEMPLATES) or not os.path.isdir(SERVANT_ASSETS),
        reason="production CN templates or servants assets dir not available",
    )
    def test_reads_cn_command_card_crit_chances(self, cv_session):
        shared_templates = os.path.join(
            REPO_ROOT, "src-tauri", "resources", "servers", "shared", "templates"
        )
        assert cv_session.store.load_templates(shared_templates, key_prefix="shared")["ok"] is True
        result = cv_session.store.load_templates(CN_TEMPLATES, append=True)
        assert result["ok"] is True
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/cards/cn_command_crit.jpg"))
        assert img is not None, "battle/cards/cn_command_crit.jpg fixture missing"

        result = cv_cards._find_command_cards(
            cv_session.store,
            img,
            list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
            [315, 211, 284],
            SERVANT_ASSETS,
        )
        cards = result["cards"]
        assert [c.get("suit") for c in cards] == ["q", "b", "b", "a", "a"]
        assert [c.get("servantId") for c in cards] == [315, 211, 211, 284, 284]
        assert [c.get("critChance") for c in cards] == [20, 70, 70, 30, 60]

        # Per-digit reads are surfaced for the debug log even when the
        # hundreds slot is empty: 3 reads per card, each with the schema
        # {"digit": int | None, "score": float, "kept": bool}.
        for card, expected in zip(cards, [20, 70, 70, 30, 60]):
            reads = card.get("critDigitReads")
            assert reads is not None and len(reads) == 3, card
            for r in reads:
                assert set(r.keys()) >= {"digit", "score", "kept"}
                assert isinstance(r["score"], float) and r["score"] >= 0.0
                if r["digit"] is not None:
                    assert 0 <= r["digit"] <= 9
            # Hundreds slot is always empty for 2-digit values; tens +
            # ones must both clear the threshold and match the digits of
            # the assembled crit value.
            assert reads[0]["kept"] is False, card
            assert reads[1]["kept"] is True and reads[1]["digit"] == expected // 10, card
            assert reads[2]["kept"] is True and reads[2]["digit"] == 0, card

    @pytest.mark.skipif(
        not os.path.isdir(CN_TEMPLATES),
        reason="production CN templates dir not available",
    )
    @pytest.mark.parametrize("size", [None, (1280, 720), (1600, 896)])
    def test_reads_cn_command_card_mixed_crit_chances(self, cv_session, size):
        self._load(cv_session)
        result = cv_session.store.load_templates(CN_TEMPLATES, append=True)
        assert result["ok"] is True
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/cards/cn_command_mixed_crit.png"))
        assert img is not None, "battle/cards/cn_command_mixed_crit.png fixture missing"
        if size:
            img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)

        result = cv_cards._find_command_cards(
            cv_session.store,
            img,
            list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
            [315, 211, 284],
            SERVANT_ASSETS,
        )
        assert [c.get("suit") for c in result["cards"]] == ["b", "b", "a", "a", "b"]
        assert [c.get("isSupport") for c in result["cards"]] == [True, False, False, False, False]
        assert [c.get("critChance") for c in result["cards"]] == [30, 10, 20, 10, 40]

    @pytest.mark.skipif(
        not os.path.isdir(CN_TEMPLATES),
        reason="production CN templates dir not available",
    )
    @pytest.mark.parametrize("size", [None, (1280, 720), (1600, 904)])
    def test_reads_cn_command_card_100_crit_chance(self, cv_session, size):
        self._load(cv_session)
        result = cv_session.store.load_templates(CN_TEMPLATES, append=True)
        assert result["ok"] is True
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/cards/cn_command_crit_100.jpg"))
        assert img is not None, "battle/cards/cn_command_crit_100.jpg fixture missing"
        if size:
            img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)

        result = cv_cards._find_command_cards(
            cv_session.store,
            img,
            list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
            [315, 211, 284],
            SERVANT_ASSETS,
        )
        cards = result["cards"]
        assert [c.get("critChance") for c in cards] == [50, None, None, 100, 70]

        # The "100" card must show three kept digits (1/0/0); the two
        # support cards in the middle have no crit value rendered, so
        # every per-slot read should fall below the threshold (kept=False).
        reads_100 = cards[3]["critDigitReads"]
        assert [r["digit"] for r in reads_100] == [1, 0, 0]
        assert all(r["kept"] for r in reads_100)
        for empty_idx in (1, 2):
            reads_empty = cards[empty_idx]["critDigitReads"]
            assert all(not r["kept"] for r in reads_empty), reads_empty

    def test_face_template_caching(self, cv_session, tmp_path):
        # Build a minimal assets dir with a synthetic 256x256 face.
        sid = 12345
        folder = tmp_path / str(sid)
        folder.mkdir()
        face = _gradient_patch(256)
        cv2.imwrite(str(folder / "card_servant_1.png"), face)

        # First load goes through cv2.imread; second hits the cache.

        path = str(folder / "card_servant_1.png")
        a = cv_faces._load_face_template(cv_session.store, path, 64)
        b = cv_faces._load_face_template(cv_session.store, path, 64)
        assert a is b
        # Templates are cropped to the top FACE_CROP_REL_H of the source
        # before being resized to target_w (preserving crop aspect ratio),
        # so the result is rectangular, not square.
        expected_h = max(1, int(round(64 * cv_faces.FACE_CROP_REL_H)))
        assert a.shape == (expected_h, 64)

        # Different target_w = different cache entry.
        c = cv_faces._load_face_template(cv_session.store, path, 80)
        assert c is not a
        expected_h2 = max(1, int(round(80 * cv_faces.FACE_CROP_REL_H)))
        assert c.shape == (expected_h2, 80)

    def test_servant_identification_screens_candidates_then_verifies(
        self, cv_session, monkeypatch, tmp_path
    ):
        """Candidate faces are screened at the coarse scale and only the
        shortlist is re-scored at full resolution.

        Pins both halves of the optimisation: the coarse screen must still
        put the real portrait first, and the full-resolution verification
        must still reject a portrait that isn't on screen.
        """
        self._load(cv_session)
        width, height = 1920, 1080
        img = _make_bgr_image(width, height, bgr=(24, 24, 24))
        slot_px = cv_geometry._slot_to_pixels(
            cv_cards.DEFAULT_COMMAND_CARD_SLOTS[0], width, height
        )
        fx, fy, _fw, _fh = cv_faces._face_search_bbox(slot_px, width, height)
        target_w = int(round(slot_px[2] * cv_faces.FACE_RESIZE_CARD_REL))

        rng = np.random.default_rng(7)
        portrait = rng.integers(0, 255, (160, 120), dtype=np.uint8)
        crop = portrait[: portrait.shape[0] // 2, :]
        patch = cv2.resize(
            crop,
            (target_w, max(1, int(round(target_w * crop.shape[0] / crop.shape[1])))),
            interpolation=cv2.INTER_AREA,
        )
        img[fy + 6 : fy + 6 + patch.shape[0], fx + 4 : fx + 4 + patch.shape[1]] = (
            cv2.cvtColor(patch, cv2.COLOR_GRAY2BGR)
        )

        on_screen_id, off_screen_id = 12345, 54321
        for sid, art in (
            (on_screen_id, portrait),
            (off_screen_id, rng.integers(0, 255, (160, 120), dtype=np.uint8)),
        ):
            folder = tmp_path / str(sid)
            folder.mkdir()
            cv2.imwrite(str(folder / "card_servant_1.png"), art)

        gray = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)
        seen_target_widths = []
        original = cv_faces._score_face_template

        def spy(store, search_roi, path, candidate_w, crop_y0, crop_y1):
            seen_target_widths.append(candidate_w)
            return original(store, search_roi, path, candidate_w, crop_y0, crop_y1)

        monkeypatch.setattr(cv_faces, "_score_face_template", spy)

        ident = cv_faces._identify_servant_in_slot(
            cv_session.store,
            gray,
            slot_px,
            [off_screen_id, on_screen_id],
            str(tmp_path),
            0.5,
        )

        assert ident is not None
        assert ident["servantId"] == on_screen_id
        assert ident["ascension"] == 1
        assert ident["faceScore"] > 0.9
        # Coarse screen at half the final width, then the full-resolution
        # verification of the shortlist.
        coarse_w = int(
            round(slot_px[2] * cv_faces.FACE_RESIZE_CARD_REL * cv_faces.FACE_COARSE_SCALE)
        )
        assert min(seen_target_widths) == coarse_w
        assert max(seen_target_widths) == target_w

        # A candidate list without the on-screen servant must not produce a
        # match even though the coarse screen always returns some ranking.
        assert (
            cv_faces._identify_servant_in_slot(
                cv_session.store,
                gray,
                slot_px,
                [off_screen_id],
                str(tmp_path),
                0.5,
            )
            is None
        )

    @pytest.mark.skipif(
        not os.path.isdir(CN_TEMPLATES),
        reason="production CN templates dir not available",
    )
    def test_command_card_crit_reads_are_optional(self, cv_session, monkeypatch):
        """Callers that don't consume crit chances must not pay for the
        per-digit read, while the digit ROIs stay available for overlays."""
        self._load(cv_session)
        assert cv_session.store.load_templates(CN_TEMPLATES, append=True)["ok"] is True
        img = cv2.imread(
            os.path.join(SCREENSHOTS, "battle/cards/cn_command_crit.jpg")
        )
        assert img is not None, "battle/cards/cn_command_crit.jpg fixture missing"

        calls = []
        original = cv_cards._read_crit_digits

        def spy(*args, **kwargs):
            calls.append(1)
            return original(*args, **kwargs)

        monkeypatch.setattr(cv_cards, "_read_crit_digits", spy)

        result = cv_cards._find_command_cards(
            cv_session.store,
            img,
            list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
            [],
            None,
            0.5,
            False,
        )

        assert calls == []
        for card in result["cards"]:
            assert "critChance" not in card
            assert "critDigitReads" not in card
            assert len(card["critDigitRegions"]) == 3

        # The default keeps reading the digits.
        result = cv_cards._find_command_cards(
            cv_session.store, img, list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS), [], None
        )
        assert calls
        assert [card.get("critChance") for card in result["cards"]] == [
            20,
            70,
            70,
            30,
            60,
        ]
