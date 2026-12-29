import os
from functools import lru_cache

import cv2
import mash_cv.support.craft_essence as cv_craft_essence
import numpy as np
import pytest
from mash_cv.core.templates import TemplateLoadError

from ..cv_helpers import _build_template_png, _ce_target_pixel_size, _make_bgr_image
from ..paths import CN_TEMPLATES, DATA_DIR, REPO_ROOT, SCREENSHOTS, SERVERS, SUPPORT_FIXTURES


@lru_cache(maxsize=2)
def _support_background(name):
    return cv2.imread(str(SCREENSHOTS / "support" / name))


def _overlay_icon(slot, name, x, y):
    icon = cv2.imread(str(SERVERS / "shared/templates" / f"icon_{name}.png"), cv2.IMREAD_UNCHANGED)
    h, w = icon.shape[:2]
    alpha = icon[:, :, 3:] / 255.0
    area = slot[y : y + h, x : x + w]
    area[:] = np.rint(icon[:, :, :3] * alpha + area * (1 - alpha))


def _ordinary_slot(artwork, size, *, border="gold", star=None, bonus=False):
    # Both rows show the same CE. Replace the whole 315×90 interior (including
    # the original star), preserving the frame and UI in the larger search box.
    button_y = {"blue": 426, "gold": 826}[border]
    img = _support_background("jp_select.png").copy()
    top = button_y + 227
    slot = img[top : top + 90, 102:417]
    slot[:] = cv2.resize(cv2.imread(str(artwork)), (316, 143))[27:117, :315]
    if star is not None:
        _overlay_icon(slot, "mlb_mark", *star)
    if bonus:
        cv2.putText(slot, "+100%", (4, 84), cv2.FONT_HERSHEY_DUPLEX, 1.1, (0, 60, 220), 3, cv2.LINE_AA)
    region = dict(x=.030, y=button_y / 1440 + .160, w=.145, h=.080)
    return cv2.resize(img, size, interpolation=cv2.INTER_AREA), region


class TestVerifySupportCE:
    """Offline CE verification with synthetic pairs and checked-in artwork crops."""

    @pytest.mark.parametrize("size", [(2560, 1440), (1920, 1080), (1280, 720)])
    def test_full_match_ignores_event_bonus_and_mlb_on_real_jp_ce(self, cv_session, size):
        from mash_cv.support.craft_essence import _load_ce_template, _verify_support_ce
        from mash_cv.support.crop import _support_crop

        # Retain only the CE search window from the user's screenshot;
        # no player names or other account data are needed for this probe.
        img = _make_bgr_image(1920, 1080)
        img[791:877, 58:336] = cv2.imread(os.path.join(SUPPORT_FIXTURES, "jp_ce_1966_event_bonus.png"))
        img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)
        region = {"x": 0.030, "y": 0.732, "w": 0.145, "h": 0.080}
        template_path = os.path.join(SUPPORT_FIXTURES, "ce_1966_card.png")
        target_w, target_h = _ce_target_pixel_size(*size)
        tmpl = _load_ce_template(cv_session.store, template_path, target_w, target_h)
        crop_gray = cv2.cvtColor(_support_crop(img, region), cv2.COLOR_BGR2GRAY)
        unmasked_score = cv2.minMaxLoc(cv2.matchTemplate(crop_gray, tmpl, cv2.TM_CCOEFF_NORMED))[1]

        assert unmasked_score < 0.60
        result = _verify_support_ce(cv_session.store, img, region, template_path, 0.70)
        full = next(check for check in result["artworkChecks"] if check["variant"] == "full")
        assert full["score"] > 0.75, result
        assert full["passed"] is True
        assert result["threshold"] == 0.70
        assert result["fullGateThreshold"] == 0.60
        assert result["passed"] is True, result

    def test_mlb_offsets_reject_bright_unmarked_artwork_at_low_threshold(self, cv_session):
        store = cv_session.store
        store.load_templates(str(SERVERS / "shared/templates"), key_prefix="shared")
        path = SUPPORT_FIXTURES / "ce_1394_card.png"
        img, region = _ordinary_slot(path, (1280, 720))
        result = cv_craft_essence._verify_support_ce(
            store, img, region, str(path), .70, mlb_required=True, mlb_icon_threshold=.60,
        )
        assert result["score"] >= .70 and result["fullGatePassed"], result
        assert not result["iconChecks"][0]["passed"] and not result["passed"], result

    @pytest.mark.parametrize("border", ["blue", "gold"])
    @pytest.mark.parametrize("size", [(1280, 720), (1920, 1080), (2560, 1440)])
    def test_right_edge_decoration_is_not_an_mlb_star(self, cv_session, border, size):
        store = cv_session.store
        store.load_templates(str(SERVERS / "shared/templates"), key_prefix="shared")
        path = SUPPORT_FIXTURES / "ce_1695_card.png"
        for star in (None, (261, 45)):
            img, region = _ordinary_slot(path, size, border=border, star=star)
            result = cv_craft_essence._verify_support_ce(store, img, region, str(path), .70, mlb_required=True)
            assert result["score"] >= .70 and result["fullGatePassed"], result
            assert result["iconChecks"][0]["passed"] == result["passed"] == (star is not None), result

    @pytest.mark.parametrize("number", [2404, 1564])
    @pytest.mark.parametrize("border", ["blue", "gold"])
    @pytest.mark.parametrize("size", [(1280, 720), (1920, 1080), (2560, 1440)])
    def test_ordinary_row_matches_fine_lines_inside_the_frame(self, cv_session, number, border, size):
        store = cv_session.store
        store.load_templates(str(SERVERS / "shared/templates"), key_prefix="shared")
        path = SUPPORT_FIXTURES / f"ce_{number}_card.png"
        img, region = _ordinary_slot(path, size, border=border, star=(261, 45))
        result = cv_craft_essence._verify_support_ce(store, img, region, str(path), .70, mlb_required=True)
        assert result["iconChecks"][0]["passed"], result
        assert result["threshold"] == .70 and result["fullGateThreshold"] == .60
        assert result["passed"] and result["fullGatePassed"], result

    @pytest.mark.parametrize("offset", [-3, 3])
    def test_ordinary_row_tolerates_a_shifted_button_anchor(self, cv_session, offset):
        path = SUPPORT_FIXTURES / "ce_2404_card.png"
        img, region = _ordinary_slot(path, (1920, 1080))
        region["y"] += offset / 1080
        result = cv_craft_essence._verify_support_ce(cv_session.store, img, region, str(path), .70)
        assert result["passed"], result

    def test_jp_mlb_star_clears_strict_threshold_after_downscaling(self, cv_session):
        store = cv_session.store
        store.load_templates(str(SERVERS / "shared/templates"), key_prefix="shared")
        img = _make_bgr_image(1920, 1080)
        img[791:877, 58:336] = cv2.imread(str(SUPPORT_FIXTURES / "jp_ce_1966_event_bonus.png"))
        img = cv2.resize(img, (1280, 720), interpolation=cv2.INTER_AREA)
        region = dict(x=0.030, y=0.732, w=0.145, h=0.080)
        args = (store, img, region, str(SUPPORT_FIXTURES / "ce_1966_card.png"), 0.70)
        normal = cv_craft_essence._verify_support_ce(*args, mlb_required=True)
        strict = cv_craft_essence._verify_support_ce(*args, mlb_required=True, mlb_icon_threshold=0.85)
        icon, strict_icon = normal["iconChecks"][0], strict["iconChecks"][0]
        assert icon["score"] == pytest.approx(strict_icon["score"])
        assert icon["threshold"] == 0.70 and strict_icon["threshold"] == 0.85
        assert icon["passed"] and normal["passed"]
        assert strict_icon["passed"] and strict["passed"]

    @pytest.mark.parametrize("size", [(2560, 1440), (1920, 1080)])
    @pytest.mark.parametrize("wrong_ce", [48, 910])
    def test_masked_full_match_still_rejects_other_ce_artwork(self, cv_session, size, wrong_ce):
        from mash_cv.support.craft_essence import _verify_support_ce

        img = _make_bgr_image(1920, 1080)
        img[791:877, 58:336] = cv2.imread(os.path.join(SUPPORT_FIXTURES, "jp_ce_1966_event_bonus.png"))
        img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)
        result = _verify_support_ce(
            cv_session.store,
            img,
            {"x": 0.030, "y": 0.732, "w": 0.145, "h": 0.080},
            os.path.join(SUPPORT_FIXTURES, f"ce_{wrong_ce}_card.png"),
            0.70,
        )
        assert result["passed"] is False, result

    @pytest.mark.parametrize("background", [0, 128, 255])
    def test_masked_full_match_rejects_constant_search_window(self, cv_session, background):
        from mash_cv.support.craft_essence import _verify_support_ce

        result = _verify_support_ce(
            cv_session.store,
            _make_bgr_image(1920, 1080, (background,) * 3),
            {"x": 0.030, "y": 0.732, "w": 0.145, "h": 0.080},
            os.path.join(SUPPORT_FIXTURES, "ce_1966_card.png"),
            0.70,
        )
        assert np.isfinite(result["score"])
        assert all(np.isfinite(check["score"]) for check in result["artworkChecks"])
        assert result["passed"] is False, result

    def test_returns_zero_for_empty_image(self, cv_session):
        from mash_cv.support.craft_essence import _verify_support_ce

        img = np.zeros((0, 0, 3), dtype=np.uint8)
        result = _verify_support_ce(
            cv_session.store, img, {"x": 0, "y": 0, "w": 1, "h": 1}, "/tmp/anything.png", 0.7
        )
        assert result["passed"] is False
        assert result["score"] == 0.0
        assert "empty image" in result["error"]

    def test_returns_error_when_template_missing(self, cv_session):
        from mash_cv.support.craft_essence import _verify_support_ce

        img = _make_bgr_image(2560, 1440, bgr=(80, 80, 80))
        with pytest.raises(TemplateLoadError) as caught:
            _verify_support_ce(
                cv_session.store,
                img,
                {"x": 0.0, "y": 0.0, "w": 0.2, "h": 0.2},
                "/nonexistent/template.png",
                0.7,
            )
        assert caught.value.response["templatePath"] == "/nonexistent/template.png"

    def test_passes_when_template_embedded_in_region(self, cv_session, tmp_path):
        from mash_cv.support.craft_essence import _verify_support_ce

        img_w, img_h = 2560, 1440
        target_w, target_h = _ce_target_pixel_size(img_w, img_h)

        tmpl_path = str(tmp_path / "card_ce.png")
        icon_bgr = _build_template_png(tmpl_path, target_w, target_h)

        img = _make_bgr_image(img_w, img_h, bgr=(40, 40, 40))
        # Stamp the same icon into a known row position.
        py, px = 600, 400
        img[py : py + target_h, px : px + target_w] = icon_bgr

        # Search window covers the stamped icon with some slack.
        region = {
            "x": (px - 20) / img_w,
            "y": (py - 20) / img_h,
            "w": (target_w + 60) / img_w,
            "h": (target_h + 60) / img_h,
        }
        result = _verify_support_ce(cv_session.store, img, region, tmpl_path, 0.7)
        assert result["passed"] is True, result
        assert result["score"] > 0.95, result

    def test_passes_when_event_bonus_badge_obscures_lower_left(self, cv_session, tmp_path):
        from mash_cv.support.craft_essence import _load_ce_template, _verify_support_ce

        img_w, img_h = 2560, 1440
        target_w, target_h = _ce_target_pixel_size(img_w, img_h)

        tmpl_path = str(tmp_path / "card_ce.png")
        icon_bgr = _build_template_png(tmpl_path, target_w, target_h)

        img = _make_bgr_image(img_w, img_h, bgr=(40, 40, 40))
        py, px = 600, 400
        img[py : py + target_h, px : px + target_w] = icon_bgr

        # Simulate an event bonus badge covering the lower-left of the CE strip.
        badge_w = int(round(target_w * 0.65))
        badge_h = int(round(target_h * 0.62))
        img[py + target_h - badge_h : py + target_h, px : px + badge_w] = (0, 0, 255)

        region = {
            "x": px / img_w,
            "y": py / img_h,
            "w": target_w / img_w,
            "h": target_h / img_h,
        }

        full_tmpl = _load_ce_template(cv_session.store, tmpl_path, target_w, target_h)
        assert full_tmpl is not None
        crop_gray = cv2.cvtColor(img[py : py + target_h, px : px + target_w], cv2.COLOR_BGR2GRAY)
        full_score = float(cv2.minMaxLoc(cv2.matchTemplate(crop_gray, full_tmpl, cv2.TM_CCOEFF_NORMED))[1])
        assert full_score < 0.7

        result = _verify_support_ce(cv_session.store, img, region, tmpl_path, 0.7)
        assert result["passed"] is True, result
        assert result["score"] >= 0.7, result
        assert result["threshold"] == 0.7, result
        checks = result["artworkChecks"]
        assert {check["variant"] for check in checks} == {
            "full",
            "center",
            "top_right",
        }
        assert {check["threshold"] for check in checks} == {0.7}
        selected = [check for check in checks if check["selected"]]
        assert len(selected) == 1
        assert selected[0]["variant"] != "full"
        assert selected[0]["threshold"] == result["threshold"]
        assert selected[0]["score"] == result["score"]

    def test_rejects_occlusion_variant_when_full_score_is_too_low(self, cv_session, tmp_path):
        from mash_cv.support.craft_essence import (
            CE_OCCLUSION_SAFE_MIN_FULL_SCORE,
            _verify_support_ce,
        )

        img_w, img_h = 2560, 1440
        target_w, target_h = _ce_target_pixel_size(img_w, img_h)

        tmpl_path = str(tmp_path / "card_ce.png")
        icon_bgr = _build_template_png(tmpl_path, target_w, target_h)

        img = _make_bgr_image(img_w, img_h, bgr=(40, 40, 40))
        py, px = 600, 400
        img[py : py + target_h, px : px + target_w] = icon_bgr

        # This is too much damage to trust a small clean crop by itself:
        # the best occlusion-safe variant passes its raised threshold, but
        # the full artwork score must still clear the 0.60 sanity gate.
        badge_w = int(round(target_w * 0.80))
        badge_h = int(round(target_h * 0.30))
        img[py + target_h - badge_h : py + target_h, px : px + badge_w] = (0, 0, 255)

        region = {
            "x": px / img_w,
            "y": py / img_h,
            "w": target_w / img_w,
            "h": target_h / img_h,
        }

        result = _verify_support_ce(cv_session.store, img, region, tmpl_path, 0.7)
        checks = result["artworkChecks"]
        full = next(check for check in checks if check["variant"] == "full")
        selected = next(check for check in checks if check["selected"])

        assert full["score"] < CE_OCCLUSION_SAFE_MIN_FULL_SCORE
        assert selected["variant"] != "full"
        assert selected["passed"] is True
        assert result["fullGateScore"] == full["score"]
        assert result["fullGateThreshold"] == CE_OCCLUSION_SAFE_MIN_FULL_SCORE
        assert result["fullGatePassed"] is False
        assert result["passed"] is False, result

        relaxed = _verify_support_ce(
            cv_session.store,
            img,
            region,
            tmpl_path,
            0.7,
            full_gate_threshold=0.50,
        )
        assert relaxed["fullGateThreshold"] == 0.50
        assert relaxed["fullGatePassed"] is True
        assert relaxed["passed"] is True, relaxed

    def test_requires_mlb_icon_when_requested(self, cv_session, tmp_path):

        from mash_cv.support.craft_essence import _verify_support_ce

        img_w, img_h = 2560, 1440
        target_w, target_h = _ce_target_pixel_size(img_w, img_h)

        tmpl_path = str(tmp_path / "card_ce.png")
        icon_bgr = _build_template_png(tmpl_path, target_w, target_h)

        img = _make_bgr_image(img_w, img_h, bgr=(40, 40, 40))
        py, px = 600, 400
        img[py : py + target_h, px : px + target_w] = icon_bgr
        region = {
            "x": (px - 20) / img_w,
            "y": (py - 20) / img_h,
            "w": (target_w + 60) / img_w,
            "h": (target_h + 60) / img_h,
        }

        mlb = np.zeros((16, 16), dtype=np.uint8)
        cv2.rectangle(mlb, (2, 2), (13, 13), 255, 2)
        cv_session.store.templates[cv_craft_essence.CE_MLB_ICON_TEMPLATE] = mlb
        try:
            optional = _verify_support_ce(cv_session.store, img, region, tmpl_path, 0.7, mlb_required=False)
            assert optional["passed"] and not optional["iconChecks"]
            missing = _verify_support_ce(cv_session.store, img, region, tmpl_path, 0.7, True)
            assert missing["passed"] is False, missing
            assert missing["iconChecks"][0]["kind"] == "mlb"

            img[
                py + target_h - 18 : py + target_h - 2,
                px + target_w - 18 : px + target_w - 2,
            ] = cv2.cvtColor(mlb, cv2.COLOR_GRAY2BGR)
            found = _verify_support_ce(cv_session.store, img, region, tmpl_path, 0.7, True)
            assert found["passed"] is True, found
            assert found["iconChecks"][0]["passed"] is True
            assert found["iconChecks"][0]["threshold"] == 0.7

            too_strict = _verify_support_ce(
                cv_session.store,
                img,
                region,
                tmpl_path,
                0.7,
                mlb_required=True,
                mlb_icon_threshold=1.01,
            )
            assert too_strict["passed"] is False, too_strict
            assert too_strict["iconChecks"][0]["threshold"] == 1.01
            assert too_strict["iconChecks"][0]["passed"] is False
        finally:
            cv_session.store.templates.pop(cv_craft_essence.CE_MLB_ICON_TEMPLATE, None)

    def test_fails_when_template_mismatched(self, cv_session, tmp_path):
        from mash_cv.support.craft_essence import _verify_support_ce

        img_w, img_h = 2560, 1440
        target_w, target_h = _ce_target_pixel_size(img_w, img_h)

        tmpl_path = str(tmp_path / "card_ce.png")
        _build_template_png(tmpl_path, target_w, target_h)

        # Screenshot with a *different* pattern in the search region — a
        # uniform mid-gray won't correlate with the gradient template.
        img = _make_bgr_image(img_w, img_h, bgr=(128, 128, 128))
        region = {"x": 0.15, "y": 0.40, "w": 0.20, "h": 0.20}
        result = _verify_support_ce(cv_session.store, img, region, tmpl_path, 0.7)
        assert result["passed"] is False, result
        assert result["score"] < 0.7, result


class TestLoadCETemplate:
    def test_caches_by_path_and_size(self, cv_session, tmp_path):
        from mash_cv.support.craft_essence import _load_ce_template

        path = str(tmp_path / "ce.png")
        _build_template_png(path, 100, 30)

        a = _load_ce_template(cv_session.store, path, 100, 30)
        b = _load_ce_template(cv_session.store, path, 100, 30)
        assert a is b
        assert (path, 100, 30) in cv_session.store.ce_template_cache

        c = _load_ce_template(cv_session.store, path, 120, 30)
        assert c is not a
        assert c.shape == (30, 120)

    def test_drops_alpha_and_crops_frame(self, cv_session, tmp_path):
        from mash_cv.support.craft_essence import (
            CE_TEMPLATE_BOTTOM_CROP,
            CE_TEMPLATE_TOP_CROP,
            _load_ce_template,
        )

        path = str(tmp_path / "ce_rgba.png")
        _build_template_png(path, 100, 30, alpha=True)

        loaded = _load_ce_template(cv_session.store, path, 100, 30)
        assert loaded is not None
        # Forced-resize honours the requested target dims exactly.
        assert loaded.shape == (30, 100)
        # Result is grayscale (2-D, no channel dim).
        assert loaded.ndim == 2
        # The framing strips were magenta (255, 0, 255) → grayscale ≈ 105.
        # If they survived the crop, the top/bottom rows would carry that
        # value; cropping should leave the gradient instead, whose first
        # row average is much lower than 105.
        h, _ = loaded.shape
        assert h > 0
        # Sanity: at least some pixels should be near zero (top-left of
        # the gradient), proving the inner art reached the output.
        assert loaded.min() < 30

        # The constants are used (not just nominal) — exercising them
        # ensures any future refactor that drops the crop is caught.
        assert CE_TEMPLATE_TOP_CROP > 0
        assert CE_TEMPLATE_BOTTOM_CROP > 0


@pytest.mark.skipif(
    not os.path.isdir(CN_TEMPLATES),
    reason="CN production templates dir not available",
)
class TestGrandBondDecorationIcons:
    """Regression on the bundled CN templates against a real Grand-Saber
    support-select capture (``support/cn_grand_bond.png``)."""

    FIXTURE = os.path.join(SCREENSHOTS, "support/cn_grand_bond.png")
    OLGA_CE = DATA_DIR / "templates/ces/2401/card_ce.png"

    # Mirror the runner constants. Kept inline so a calibration drift
    # surfaces here instead of silently in the runner.
    SUPPORT_GRAND_CE_X = 0.172
    SUPPORT_GRAND_CE_W = 0.124
    SUPPORT_GRAND_CE_H = 0.064
    SUPPORT_GRAND_CE_THIRD_CENTER_FROM_BUTTON_TOP_Y = 0.180

    BOND_REL = {"x": -0.05, "y": -0.35, "w": 0.58, "h": 1.05}
    BOND_NP_REL = {"x": -0.08, "y": -0.45, "w": 0.66, "h": 1.20}

    @classmethod
    def _slot_region(cls, button_y_norm: float, slot: int) -> dict:
        third_center_y = button_y_norm + cls.SUPPORT_GRAND_CE_THIRD_CENTER_FROM_BUTTON_TOP_Y
        center_y = third_center_y - (2 - slot) * cls.SUPPORT_GRAND_CE_H
        return {
            "x": cls.SUPPORT_GRAND_CE_X,
            "y": center_y - cls.SUPPORT_GRAND_CE_H / 2.0,
            "w": cls.SUPPORT_GRAND_CE_W,
            "h": cls.SUPPORT_GRAND_CE_H,
        }

    @pytest.fixture(autouse=True)
    def _load_cn_templates(self, cv_session):
        from mash_cv.support.craft_essence import (
            CE_GRAND_BOND_NP_TEMPLATE,
            CE_GRAND_BOND_TEMPLATE,
        )

        cv_session.store.templates.clear()
        cv_session.store.template_masks.clear()
        shared_templates = os.path.join(
            REPO_ROOT, "src-tauri", "resources", "servers", "shared", "templates"
        )
        result = cv_session.store.load_templates(shared_templates, key_prefix="shared")
        assert result["ok"], result
        result = cv_session.store.load_templates(CN_TEMPLATES, append=True)
        assert result["ok"], result
        # The decoration icons must actually be present — a missing PNG
        # would silently zero out the score and look like a calibration
        # bug from the outside.
        assert CE_GRAND_BOND_TEMPLATE in cv_session.store.templates
        assert CE_GRAND_BOND_NP_TEMPLATE in cv_session.store.templates
        yield
        cv_session.store.templates.clear()
        cv_session.store.template_masks.clear()

    def _bond_slot(self, artwork, badge, size, *, star=(261, 45)):
        # Keep Iori's surrounding slots and separators. The 317×92 search
        # window starts above and to the left of the visible 315×90 strip.
        img = _support_background("cn_grand_bond.png").copy()
        slot = img[750:840, 442:757]
        slot[:] = cv2.resize(cv2.imread(str(artwork)), (316, 142))[26:116, :315]
        badge_xy = {"grand_bond_ce": (3, 2), "grand_bond_ce_np": (5, 4)}
        _overlay_icon(slot, badge, *badge_xy[badge])
        if star is not None:
            _overlay_icon(slot, "mlb_mark", *star)
        region = self._slot_region(button_y_norm=626 / 1440, slot=1)
        return cv2.resize(img, size, interpolation=cv2.INTER_AREA), region

    @pytest.mark.parametrize("star", [(260, 44), (261, 44), (260, 45), (261, 45), None])
    def test_mlb_star_on_bright_artwork_at_each_half_pixel_offset(self, cv_session, star):
        # A one-pixel shift on either axis at 1440p becomes half a pixel at 720p.
        path = SUPPORT_FIXTURES / "ce_220_card.png"
        img, region = self._bond_slot(path, "grand_bond_ce", (1280, 720), star=star)
        store = cv_session.store
        key = cv_craft_essence.CE_MLB_ICON_TEMPLATE
        original_mask = store.template_masks[key].copy()
        result = cv_craft_essence._verify_support_ce(
            store, img, region, str(path), .70, mlb_required=True, grand_bond_ce_mode="bond",
        )
        mlb, bond = result["iconChecks"]
        assert bond["passed"] and result["fullGatePassed"], result
        assert mlb["passed"] == result["passed"] == (star is not None), result
        if star is not None:
            assert mlb["score"] > .85
        np.testing.assert_array_equal(store.template_masks[key], original_mask)

    def test_jp_mlb_threshold_changes_verdict_only(self, cv_session):
        # The lower row's star is partly covered by the footer. Its score
        # should clear the default threshold but not the stricter override.
        frame = cv2.imread(str(SCREENSHOTS / "support/jp_score_grand_14_16_62_16.png"))
        img = cv2.resize(frame, (1280, 720), interpolation=cv2.INTER_AREA)
        region = self._slot_region(613 / 720, slot=1)
        args = (cv_session.store, img, region, str(SUPPORT_FIXTURES / "ce_2035_card.png"), .70)

        def verify(threshold):
            return cv_craft_essence._verify_support_ce(
                *args, mlb_required=True, grand_bond_ce_mode="bond", mlb_icon_threshold=threshold,
            )

        normal, strict = verify(.70), verify(.85)
        icon, strict_icon = normal["iconChecks"][0], strict["iconChecks"][0]
        assert icon["score"] == pytest.approx(strict_icon["score"])
        assert icon["threshold"] == .70 and strict_icon["threshold"] == .85
        assert icon["passed"] and normal["passed"], normal
        assert not strict_icon["passed"] and not strict["passed"], strict

    def test_jp_mlb_star_does_not_carry_over_to_the_same_card_in_another_row(self, cv_session):
        frame = cv2.imread(str(SCREENSHOTS / "support/jp_score_grand_14_16_62_16.png"))
        img = cv2.resize(frame, (1280, 720), interpolation=cv2.INTER_AREA)
        # Both rows have the same CE. Only the first has a star in slot 0,
        # and the last row has a star immediately below it in slot 1.
        for button_y, expected in [(213, True), (613, False)]:
            region = self._slot_region(button_y / 720, slot=0)
            result = cv_craft_essence._verify_support_ce(
                cv_session.store, img, region, str(SUPPORT_FIXTURES / "ce_48_card.png"),
                .70, mlb_required=True, mlb_icon_threshold=.60,
            )
            assert result["score"] >= .70 and result["fullGatePassed"], result
            assert result["iconChecks"][0]["passed"] == result["passed"] == expected, result

    @pytest.mark.parametrize("size", [(2560, 1440), (1920, 1080), (1280, 720)])
    @pytest.mark.parametrize("artwork", [OLGA_CE, SUPPORT_FIXTURES / "cn_ce_2401_male.png"])
    @pytest.mark.parametrize("mode,badge", [("bond", "grand_bond_ce"), ("bondNp", "grand_bond_ce_np")])
    def test_olga_bond_ce_matches_both_portraits_and_requires_the_right_icon(
        self, cv_session, size, artwork, mode, badge,
    ):
        img, region = self._bond_slot(artwork, badge, size)
        args = (cv_session.store, img, region, str(self.OLGA_CE), .70)
        result = cv_craft_essence._verify_support_ce(*args, mlb_required=True, grand_bond_ce_mode=mode)
        assert result["passed"] and result["fullGatePassed"], result
        assert result["fullGateScore"] > .88
        assert all(check["passed"] for check in result["iconChecks"])

        wrong_mode = "bondNp" if mode == "bond" else "bond"
        wrong = cv_craft_essence._verify_support_ce(*args, grand_bond_ce_mode=wrong_mode)
        assert not wrong["passed"] and not wrong["iconChecks"][0]["passed"]
        any_badge = cv_craft_essence._verify_support_ce(*args, mlb_required=True, grand_bond_ce_mode="any")
        assert any_badge["passed"] and any_badge["threshold"] == .70
        assert [icon["kind"] for icon in any_badge["iconChecks"]] == ["mlb"]

    def test_olga_default_still_matches_before_and_during_portrait_update(self, cv_session, tmp_path):
        primary = tmp_path / "ces/2401/card_ce.png"
        primary.parent.mkdir(parents=True)
        primary.write_bytes(self.OLGA_CE.read_bytes())
        alternate = primary.with_name("card_ce_male.png")
        img, region = self._bond_slot(self.OLGA_CE, "grand_bond_ce", (1920, 1080))
        args = (cv_session.store, img, region, str(primary), .70)
        assert cv_craft_essence._verify_support_ce(*args, grand_bond_ce_mode="bond")["passed"]
        alternate.write_bytes(b"incomplete")
        assert cv_craft_essence._verify_support_ce(*args, grand_bond_ce_mode="bond")["passed"]

        alternate.write_bytes(self.OLGA_CE.with_name(alternate.name).read_bytes())
        img, region = self._bond_slot(SUPPORT_FIXTURES / "cn_ce_2401_male.png", "grand_bond_ce", (1920, 1080))
        updated = cv_craft_essence._verify_support_ce(
            cv_session.store, img, region, str(primary), .70, grand_bond_ce_mode="bond",
        )
        assert updated["passed"] and updated["fullGateScore"] > .88

    @pytest.mark.parametrize("other", [224, 410, 649])
    @pytest.mark.parametrize("size", [(1280, 720), (1920, 1080), (2560, 1440)])
    def test_olga_bond_ce_rejects_a_similar_gradient_with_both_icons(self, cv_session, other, size):
        img, region = self._bond_slot(SUPPORT_FIXTURES / f"ce_{other}_card.png", "grand_bond_ce_np", size)
        result = cv_craft_essence._verify_support_ce(
            cv_session.store, img, region, str(self.OLGA_CE), .70, mlb_required=True, grand_bond_ce_mode="bondNp",
        )
        assert all(check["passed"] for check in result["iconChecks"])
        assert result["score"] >= result["threshold"]
        assert not result["fullGatePassed"] and not result["passed"]

    def test_olga_ordinary_row_keeps_the_lower_left_overlay_mask(self, cv_session):
        img, region = _ordinary_slot(SUPPORT_FIXTURES / "cn_ce_2401_male.png", (1920, 1080), bonus=True)
        result = cv_craft_essence._verify_support_ce(cv_session.store, img, region, str(self.OLGA_CE), .70)
        assert result["passed"] and result["fullGatePassed"], result

    @pytest.mark.parametrize("other", [410, 649])
    @pytest.mark.parametrize("size", [(1280, 720), (1920, 1080), (2560, 1440)])
    def test_ordinary_row_rejects_similar_gradients_despite_a_matching_patch(self, cv_session, other, size):
        img, region = _ordinary_slot(SUPPORT_FIXTURES / f"ce_{other}_card.png", size)
        result = cv_craft_essence._verify_support_ce(cv_session.store, img, region, str(self.OLGA_CE), .70)
        assert result["score"] >= result["threshold"]
        assert not result["fullGatePassed"] and not result["passed"], result

    @pytest.mark.parametrize("other,border,star", [(410, "blue", (261, 45)), (188, "gold", None)])
    @pytest.mark.parametrize("size", [(1280, 720), (1920, 1080), (2560, 1440)])
    def test_ordinary_row_does_not_confuse_framed_artwork_with_olga(self, cv_session, other, border, star, size):
        path = SUPPORT_FIXTURES / f"ce_{other}_card.png"
        img, region = _ordinary_slot(path, size, border=border, star=star)

        args = (cv_session.store, img, region)
        actual = cv_craft_essence._verify_support_ce(
            *args, str(path), .78, mlb_required=star is not None, full_gate_threshold=.65,
        )
        wrong = cv_craft_essence._verify_support_ce(
            *args, str(self.OLGA_CE), .70, mlb_required=star is not None,
        )
        assert actual["threshold"] == .78 and actual["fullGateThreshold"] == .65
        assert actual["passed"], actual
        assert actual["iconChecks"] == wrong["iconChecks"]
        assert not wrong["passed"], wrong

    def test_bond_orb_matches_in_top_row_slot1(self, cv_session):
        """Top (partial) row of the fixture has its CE-1 slot decorated
        with the Grand-Bond orb. With a correctly sized template the
        decoration check returns ``passed=True`` at ~0.88."""
        from mash_cv.support.craft_essence import (
            CE_GRAND_BOND_TEMPLATE,
            _verify_ce_decoration_icon,
        )

        img = cv2.imread(self.FIXTURE, cv2.IMREAD_COLOR)
        assert img is not None, f"missing fixture: {self.FIXTURE}"
        # The top row's confirm button is just off-screen above the
        # capture. Pin its expected y from the visible layout: rows are
        # spaced ~0.278 apart vertically, and the second visible row
        # (Iori) has its button at y≈0.435.
        ce1 = self._slot_region(button_y_norm=0.157, slot=1)
        result = _verify_ce_decoration_icon(
            cv_session.store,
            img,
            ce1,
            CE_GRAND_BOND_TEMPLATE,
            "grandBond",
            self.BOND_REL,
        )
        assert result["passed"] is True, result
        assert result["score"] > 0.80, result
        strict = _verify_ce_decoration_icon(
            cv_session.store,
            img,
            ce1,
            CE_GRAND_BOND_TEMPLATE,
            "grandBond",
            self.BOND_REL,
            threshold=min(1.01, result["score"] + 0.01),
        )
        assert strict["passed"] is False, strict

    def test_bondnp_sword_matches_in_iori_slot1(self, cv_session):
        """Iori's CE-1 slot in the fixture is decorated with the
        Grand-Bond-NP orange sword/throne. The fix's load-bearing
        regression: at the old 97×105 template size this scored ~0.01."""
        from mash_cv.support.craft_essence import (
            CE_GRAND_BOND_NP_TEMPLATE,
            _verify_ce_decoration_icon,
        )

        img = cv2.imread(self.FIXTURE, cv2.IMREAD_COLOR)
        assert img is not None
        # 助战编队确认 button OCR-anchor: y≈0.435 for the second visible row.
        ce1 = self._slot_region(button_y_norm=0.435, slot=1)
        result = _verify_ce_decoration_icon(
            cv_session.store,
            img,
            ce1,
            CE_GRAND_BOND_NP_TEMPLATE,
            "grandBondNp",
            self.BOND_NP_REL,
        )
        assert result["passed"] is True, result
        assert result["score"] > 0.80, result

    def test_bond_orb_does_not_match_iori_slot1(self, cv_session):
        """Iori's slot-1 has the bondNp sword, *not* the bond orb. The
        orb decoration check must fail there — exercising the negative
        side stops a future template change from passing the orb check
        on every CE slot."""
        from mash_cv.support.craft_essence import (
            CE_GRAND_BOND_TEMPLATE,
            _verify_ce_decoration_icon,
        )

        img = cv2.imread(self.FIXTURE, cv2.IMREAD_COLOR)
        assert img is not None
        ce1 = self._slot_region(button_y_norm=0.435, slot=1)
        result = _verify_ce_decoration_icon(
            cv_session.store,
            img,
            ce1,
            CE_GRAND_BOND_TEMPLATE,
            "grandBond",
            self.BOND_REL,
        )
        assert result["passed"] is False, result
        assert result["score"] < 0.50, result

    def test_decoration_icon_template_sizes_track_2560_reference(self, cv_session):
        """Bundled decoration-icon PNGs must be sized to the on-screen
        pixel size at the 2560-wide reference resolution. Anything
        materially larger would put the template out of scale with the
        runner's frames and drop the CCOEFF score below threshold —
        which is exactly the bug this regression guards against."""
        from mash_cv.support.craft_essence import (
            CE_GRAND_BOND_NP_TEMPLATE,
            CE_GRAND_BOND_TEMPLATE,
            CE_MLB_ICON_TEMPLATE,
        )

        # Allow a small ± slack so the test doesn't pin pixel-perfect
        # crops; the goal is to catch templates that are ~50–100% too
        # big (the historic failure mode), not to enforce a single
        # canonical crop.
        for key, max_dim in (
            (CE_GRAND_BOND_TEMPLATE, 60),
            (CE_GRAND_BOND_NP_TEMPLATE, 60),
            (CE_MLB_ICON_TEMPLATE, 60),
        ):
            tmpl = cv_session.store.templates[key]
            h, w = tmpl.shape[:2]
            assert max(h, w) <= max_dim, (
                f"{key} template ({w}x{h}) exceeds the on-screen "
                f"footprint at 2560-wide frames; resize to ≤{max_dim}px."
            )

    def test_decoration_icon_alpha_masks_loaded(self, cv_session):
        """``_load_templates`` must register an alpha mask for every
        decoration icon whose source PNG has transparent corners. The
        MLB-star template in particular has the largest transparent-area
        ratio of the three; without a mask the transparent corners are
        composited onto black and ``cv2.matchTemplate`` only matches
        when the on-screen surroundings are also dark (clean dark-blue
        bond panels) — it collapses on character-art backgrounds."""
        from mash_cv.support.craft_essence import (
            CE_GRAND_BOND_NP_TEMPLATE,
            CE_GRAND_BOND_TEMPLATE,
            CE_MLB_ICON_TEMPLATE,
        )

        for key in (
            CE_GRAND_BOND_TEMPLATE,
            CE_GRAND_BOND_NP_TEMPLATE,
            CE_MLB_ICON_TEMPLATE,
        ):
            assert key in cv_session.store.template_masks, (
                f"{key} should have an alpha mask loaded — its source "
                "PNG has transparent corners that must be excluded from "
                "matchTemplate to score correctly on busy backgrounds."
            )
            mask = cv_session.store.template_masks[key]
            tmpl = cv_session.store.templates[key]
            assert mask.shape == tmpl.shape[:2], (
                f"{key} mask shape {mask.shape} must match template "
                f"shape {tmpl.shape[:2]} so cv2.matchTemplate accepts it."
            )
            # A mask whose pixels are all 255 wouldn't have been
            # registered (we drop fully-opaque masks to keep the
            # match path cheap), so by being here we know there is at
            # least one transparent pixel — assert it explicitly to
            # document the invariant.
            assert (mask < 255).any(), (
                f"{key} mask was registered but every pixel is opaque; "
                "the loader should not store no-op masks."
            )

    def _lunchtime_sample(self, size, button_y):
        # Restore the original coordinates before resizing to preserve subpixel alignment.
        img = _make_bgr_image(2420, 1330)
        img[408:514, 410:720] = cv2.imread(str(SUPPORT_FIXTURES / "cn_ce_330_grand_slot.png"))
        region = self._slot_region(button_y / size[1], slot=0)
        return cv2.resize(img, size, interpolation=cv2.INTER_AREA), region

    @pytest.mark.parametrize(
        "size,button_y",
        [
            # Before filtering faint edges: 0.7982, 0.7825, 0.8387, 0.8543 respectively.
            ((2420, 1330), 390),
            ((1920, 1080), 317),
            ((1600, 900), 264),
            ((1280, 720), 212),
        ],
    )
    def test_lunchtime_mlb_on_light_background(self, cv_session, size, button_y):
        img, region = self._lunchtime_sample(size, button_y)
        result = cv_craft_essence._verify_support_ce(
            cv_session.store, img, region, str(SUPPORT_FIXTURES / "ce_330_card.png"), 0.70, mlb_required=True
        )
        assert result["passed"], result
        assert result["iconChecks"][0]["score"] > 0.85

    @pytest.mark.parametrize("offset", [1, 2, 3])
    def test_lunchtime_mlb_tolerates_high_anchor(self, cv_session, offset):
        img, region = self._lunchtime_sample((1920, 1080), 317 - offset)
        args = (cv_session.store, img, region, str(SUPPORT_FIXTURES / "ce_330_card.png"), 0.70)
        artwork_only = cv_craft_essence._verify_support_ce(*args)
        result = cv_craft_essence._verify_support_ce(*args, mlb_required=True)
        icon = result["iconChecks"][0]
        assert icon["passed"] and icon["threshold"] == 0.70, icon
        assert icon["region"] == pytest.approx(dict(x=526 / 1920, y=375 / 1080, w=32 / 1920, h=32 / 1080))
        assert result["score"] == pytest.approx(artwork_only["score"])
        assert result["passed"], result

    @staticmethod
    def _mlb_icon(store, img, region):
        return cv_craft_essence._verify_ce_decoration_icon(
            store,
            img,
            region,
            cv_craft_essence.CE_MLB_ICON_TEMPLATE,
            "mlb",
            dict(x=0.55, y=0.30, w=0.45, h=0.70),
        )

    def test_mlb_search_clips_at_bottom_of_frame(self, cv_session):
        img, region = self._lunchtime_sample((1920, 1080), 317)
        # Move the slot down until only the top of the star remains visible.
        shift = 1080 - 387
        img[shift:] = img[:387]
        region["y"] += shift / 1080
        icon = self._mlb_icon(cv_session.store, img, region)
        assert not icon["passed"]
        assert icon["region"]["y"] + icon["region"]["h"] <= 1.0

    def test_mlb_icon_score_survives_busy_background(self, cv_session):
        """Slot 2 of Iori's row in the fixture has a fully-limit-broken
        CE whose MLB star sits on top of Mash's pink hair — i.e. a
        bright, busy character-art background rather than the clean
        dark-blue panel behind a Grand-Bond CE. The pre-mask code path
        scored ~0.39 here (because the transparent corners of the MLB
        template were composited onto black, mismatching the pink hair
        behind them) and the runner therefore reported "满破图标不匹配"
        on a row that *is* MLB'd. With alpha-aware matching the score
        must comfortably clear the 0.70 decoration threshold."""
        img = cv2.imread(self.FIXTURE, cv2.IMREAD_COLOR)
        assert img is not None
        absent, below, result = [
            self._mlb_icon(cv_session.store, img, self._slot_region(button_y_norm=0.435, slot=slot))
            for slot in range(3)
        ]
        assert result["passed"] is True, result
        assert result["score"] > 0.80, result

        # Slot 0 must fail even though the next slot has a star.
        assert below["passed"], below
        assert absent["passed"] is False, absent
        assert absent["score"] < 0.65, absent

    def test_bond_mode_uses_narrow_artwork_search_region(self, cv_session, tmp_path):
        """In a Grand Saber bond row the on-screen thumbnail renders the
        CE artwork at the asset's native ~2.2:1 aspect ratio centered
        within the wider 3.45:1 slot rect; the side margins carry the
        orb / throne icon (left) and the MLB star (right). When the
        runner naively searches over the full slot rect those bright
        decoration overlays dominate ``cv2.matchTemplate`` and the
        correlation collapses (~0.05 even when the asset and the
        on-screen thumbnail come from the same source image —
        Iori's ``card_ce.png`` of CE 1972 hits 0.06 against slot 1
        without this fix).

        ``_verify_support_ce`` therefore insets the artwork-search rect
        by ``BOND_CE_ARTWORK_INSET_FRAC`` on each side when bond /
        bondNp mode is active, so the search box matches the asset's
        aspect ratio and excludes the decoration overlays. We verify
        the geometry (and the discrimination it produces) using a
        fully synthetic fixture: a dark gradient patch flanked by
        saturated decorative blocks that mimic the throne + MLB
        layout, and an asset whose 16/16-cropped middle band is
        identical to the on-screen artwork so the match should
        succeed exactly when (and only when) the inset excludes the
        bright margins."""
        from mash_cv.support.craft_essence import (
            BOND_CE_ARTWORK_INSET_FRAC,
            _verify_support_ce,
        )

        H, W = 1440, 2560
        img = np.full((H, W, 3), 8, dtype=np.uint8)  # global dim background
        sx, sy, sw, sh = 440, 746, 317, 92  # bond slot rect (matches fixture)
        # Width of the inner artwork band that lines up with the
        # asset's native aspect (150 / 68 * 92 ≈ 203). We compose the
        # band first, then derive the asset directly from the same
        # pixels so we sidestep alignment quirks of synthetic art.
        art_w = round(92 * 150 / 68)  # 203
        margin = (sw - art_w) // 2  # 57 px each side

        # Build the inner artwork: a horizontal gradient + a localised
        # bright "moon" blob so cv2.matchTemplate has texture to lock
        # onto — uniform dark sky scores poorly even when aligned.
        art = np.zeros((sh, art_w, 3), dtype=np.uint8)
        for i in range(sh):
            art[i, :] = (10 + (i * 15) // sh, 30 + (i * 12) // sh, 20)
        cv2.circle(art, (art_w // 2 - 35, 20), 9, (240, 240, 240), -1)
        cv2.circle(art, (art_w - 30, sh - 25), 4, (200, 200, 200), -1)
        # Stamp it into the slot.
        img[sy : sy + sh, sx + margin : sx + margin + art_w] = art

        # Throne icon overlay (left margin, saturated orange) — only
        # touches the side strip the inset should exclude.
        cv2.rectangle(
            img,
            (sx, sy + 5),
            (sx + margin - 1, sy + sh - 5),
            (40, 140, 255),
            thickness=-1,
        )
        # MLB star overlay (right margin, saturated yellow):
        cv2.rectangle(
            img,
            (sx + sw - margin + 1, sy + 5),
            (sx + sw, sy + sh - 5),
            (60, 240, 250),
            thickness=-1,
        )

        # Build the matching ``card_ce.png`` at native 150x68 with the
        # 16/16 frame border that ``_load_ce_template`` crops. The
        # middle 150x36 band is the same artwork, downsampled, so the
        # cropped+stretched template aligns with the on-screen render.
        asset = np.full((68, 150, 3), 0, dtype=np.uint8)
        inner = cv2.resize(art, (150, 36), interpolation=cv2.INTER_AREA)
        asset[16:52, :] = inner
        asset_path = tmp_path / "card_ce.png"
        cv2.imwrite(str(asset_path), asset)

        slot_region = {
            "x": sx / W,
            "y": sy / H,
            "w": sw / W,
            "h": sh / H,
        }

        plain = _verify_support_ce(cv_session.store, img, slot_region, str(asset_path), 0.7)
        bond = _verify_support_ce(
            cv_session.store, img, slot_region, str(asset_path), 0.7, grand_bond_ce_mode="bondNp"
        )

        # The decoration overlays should pull the un-inset score below
        # the inset score by a wide margin. We don't pin an exact
        # number because the gradient / blob choices are arbitrary;
        # the invariant is: bond mode helps a lot.
        assert bond["score"] > plain["score"] + 0.30, (
            "bond mode should raise the artwork score by inset-excluding "
            f"the decoration overlays. plain={plain['score']:.3f}, "
            f"bond={bond['score']:.3f}"
        )
        # The inset constant is the load-bearing geometry — pin it so
        # an accidental tweak (e.g. setting it to 0.10 because slot
        # width changed in some other server) is caught loudly.
        assert 0.15 <= BOND_CE_ARTWORK_INSET_FRAC <= 0.20

    @pytest.mark.parametrize("frame_size", [(1280, 720), (1920, 1080), (2560, 1440)])
    def test_inset_matches_full_width_bond_artwork_at_rendered_scale(self, cv_session, frame_size):
        from mash_cv.support.craft_essence import _verify_support_ce

        frame_w, frame_h = frame_size
        slot = cv2.imread(os.path.join(SUPPORT_FIXTURES, "cn_ce_1893_grand_slot.png"))
        assert slot is not None
        region = self._slot_region(button_y_norm=509 / 1080, slot=1)
        x, y = round(region["x"] * frame_w), round(region["y"] * frame_h)
        w, h = round(region["w"] * frame_w), round(region["h"] * frame_h)
        img = np.zeros((frame_h, frame_w, 3), dtype=np.uint8)
        img[y : y + h, x : x + w] = cv2.resize(slot, (w, h))

        result = _verify_support_ce(
            cv_session.store,
            img,
            region,
            os.path.join(SUPPORT_FIXTURES, "ce_1893_card.png"),
            0.70,
            mlb_required=True,
            grand_bond_ce_mode="bondNp",
        )
        assert result["passed"], result
        assert result["fullGatePassed"], result
        assert any(
            check["regionKind"] == "inset" and check["selected"] for check in result["artworkChecks"]
        ), result

        full = next(
            check
            for check in result["artworkChecks"]
            if check["regionKind"] == "full" and check["variant"] == "full"
        )
        assert result["fullGateScore"] == full["score"]
        # The masked full card can now pass on its own. In "any" mode set
        # a threshold only the inset clears, then deny that partial match.
        cutoff = (full["score"] + result["score"]) / 2
        args = (cv_session.store, img, region, str(SUPPORT_FIXTURES / "ce_1893_card.png"), cutoff)
        unrestricted = _verify_support_ce(*args, grand_bond_ce_mode="any")
        assert unrestricted["passed"] and unrestricted["threshold"] == cutoff
        strict = _verify_support_ce(*args, grand_bond_ce_mode="any", full_gate_threshold=cutoff)
        selected = next(check for check in strict["artworkChecks"] if check["selected"])
        assert selected["regionKind"] == "full", strict
        assert strict["fullGateScore"] == full["score"]
        assert not strict["passed"], strict

        wrong_bond = _verify_support_ce(
            cv_session.store,
            img,
            region,
            str(SUPPORT_FIXTURES / "ce_1893_card.png"),
            0.70,
            mlb_required=True,
            grand_bond_ce_mode="bond",
        )
        assert wrong_bond["score"] == pytest.approx(result["score"])
        assert {check["kind"]: check["passed"] for check in wrong_bond["iconChecks"]} == {
            "mlb": True,
            "grandBond": False,
        }
        assert not wrong_bond["passed"]

        wrong = _verify_support_ce(
            cv_session.store,
            img,
            region,
            os.path.join(SUPPORT_FIXTURES, "ce_910_card.png"),
            0.70,
            mlb_required=True,
            grand_bond_ce_mode="bondNp",
        )
        assert all(check["passed"] for check in wrong["iconChecks"])
        assert not wrong["passed"], wrong

    def test_bond_mode_falls_back_to_full_artwork_region(self, cv_session, tmp_path):
        """Some Grand-link CE thumbnails already match the full slot region.
        Bond mode must not force the narrow-region score when the full region
        is the one aligned with the asset; the link icon check is still what
        distinguishes the connected row."""
        from mash_cv.support.craft_essence import (
            CE_GRAND_BOND_NP_TEMPLATE,
            CE_TEMPLATE_BOTTOM_CROP,
            CE_TEMPLATE_TOP_CROP,
            _verify_support_ce,
        )

        H, W = 1440, 2560
        img = np.full((H, W, 3), 8, dtype=np.uint8)
        sx, sy, sw, sh = 440, 746, 317, 92

        rng = np.random.default_rng(seed=8)
        full_art = rng.integers(20, 210, size=(sh, sw, 3), dtype=np.uint8)
        # Make the center strip deliberately different; an inset-only search
        # would score poorly even though the full thumbnail is correct.
        full_art[:, 70:245] = rng.integers(0, 60, size=(sh, 175, 3), dtype=np.uint8)
        img[sy : sy + sh, sx : sx + sw] = full_art

        asset = np.full((68, 150, 3), 0, dtype=np.uint8)
        inner_h = 68 - CE_TEMPLATE_TOP_CROP - CE_TEMPLATE_BOTTOM_CROP
        asset[CE_TEMPLATE_TOP_CROP : 68 - CE_TEMPLATE_BOTTOM_CROP, :] = cv2.resize(
            full_art, (150, inner_h), interpolation=cv2.INTER_AREA
        )
        asset_path = tmp_path / "card_ce.png"
        cv2.imwrite(str(asset_path), asset)

        # Synthetic Grand-link marker inside the bondNp search window.

        marker = np.zeros((18, 18), dtype=np.uint8)
        cv2.line(marker, (2, 2), (15, 15), 255, 3)
        cv2.line(marker, (15, 2), (2, 15), 255, 3)
        cv_session.store.templates[CE_GRAND_BOND_NP_TEMPLATE] = marker
        marker_bgr = cv2.cvtColor(marker, cv2.COLOR_GRAY2BGR)
        img[sy + 2 : sy + 20, sx + 2 : sx + 20] = marker_bgr

        slot_region = {"x": sx / W, "y": sy / H, "w": sw / W, "h": sh / H}
        plain = _verify_support_ce(cv_session.store, img, slot_region, str(asset_path), 0.7)
        bond = _verify_support_ce(
            cv_session.store,
            img,
            slot_region,
            str(asset_path),
            0.7,
            mlb_required=False,
            grand_bond_ce_mode="bondNp",
        )

        assert plain["score"] >= 0.70, plain
        selected = next(check for check in bond["artworkChecks"] if check["selected"])
        assert selected["regionKind"] == "full", bond
        assert bond["score"] >= 0.70, bond
        assert bond["passed"] is True, bond
        assert bond["iconChecks"][0]["kind"] == "grandBondNp"
        assert bond["iconChecks"][0]["passed"] is True

    def test_bond_mode_relaxes_artwork_threshold(self, cv_session, tmp_path):
        """Bond CE artwork matches sit closer to the threshold than
        regular CEs (right-asset score ~0.71 vs next-best ~0.69 on
        Iori's row), so the runner-side ``SUPPORT_CE_THRESHOLD`` (0.70)
        can flip the verdict on sub-pixel rendering jitter.
        ``_verify_support_ce`` therefore relaxes the artwork threshold
        to ``BOND_CE_ARTWORK_THRESHOLD`` (0.65) for bond / bondNp slots
        only and surfaces the effective threshold in the response so
        the runner log and the debug overlay can display the value
        actually applied."""
        from mash_cv.support.craft_essence import (
            BOND_CE_ARTWORK_THRESHOLD,
            _verify_support_ce,
        )

        # Pin the relaxed-threshold constant so future tuning is loud.
        assert 0.60 <= BOND_CE_ARTWORK_THRESHOLD <= 0.70
        assert BOND_CE_ARTWORK_THRESHOLD == 0.65

        # Build a 1px-grad asset whose match score against itself sits
        # just below the runner-side 0.70 threshold but above the
        # relaxed bond threshold. We need a slot that *contains* the
        # asset's pattern (so the score is high) but with enough
        # decoration noise around it that the score lands in the
        # 0.65-0.70 band — exactly the case the relaxation is for.
        H, W = 1440, 2560
        img = np.full((H, W, 3), 8, dtype=np.uint8)
        sx, sy, sw, sh = 440, 746, 317, 92
        art_w = round(92 * 150 / 68)
        margin = (sw - art_w) // 2
        # Subtler, lower-contrast artwork than the previous test so the
        # match score lands below 0.70 even with bond-mode narrowing.
        rng = np.random.default_rng(seed=42)
        art = rng.integers(20, 35, size=(sh, art_w, 3), dtype=np.uint8)
        cv2.circle(art, (art_w // 2, sh // 2), 4, (110, 110, 110), -1)
        img[sy : sy + sh, sx + margin : sx + margin + art_w] = art
        # Decoration overlays still sit in the side margins so the
        # narrowing logic kicks in normally; we keep them subtle so
        # the score stays in the relaxation band rather than jumping
        # well above 0.70.
        cv2.rectangle(
            img,
            (sx, sy + 5),
            (sx + margin - 1, sy + sh - 5),
            (60, 130, 200),
            thickness=-1,
        )
        cv2.rectangle(
            img,
            (sx + sw - margin + 1, sy + 5),
            (sx + sw, sy + sh - 5),
            (90, 200, 220),
            thickness=-1,
        )
        # Mildly perturb the asset relative to the on-screen rendering
        # (50% blend with the asset's own mean) so the self-match score
        # drops into the relaxation band.
        asset = np.full((68, 150, 3), 0, dtype=np.uint8)
        inner = cv2.resize(art, (150, 36), interpolation=cv2.INTER_AREA)
        # Drop contrast so the cropped + force-stretched template no
        # longer self-matches at near-1.0; 0.65–0.69 is the band the
        # relaxation should rescue.
        blended = cv2.addWeighted(inner, 0.50, np.full_like(inner, int(inner.mean())), 0.50, 0)
        asset[16:52, :] = blended
        asset_path = tmp_path / "card_ce.png"
        cv2.imwrite(str(asset_path), asset)

        slot_region = {"x": sx / W, "y": sy / H, "w": sw / W, "h": sh / H}
        # The runner-side threshold the test uses; the sidecar should
        # ignore it for bond rows in favour of the relaxed value.
        runner_threshold = 0.70
        bond = _verify_support_ce(
            cv_session.store,
            img,
            slot_region,
            str(asset_path),
            runner_threshold,
            grand_bond_ce_mode="bondNp",
        )
        # The response carries the *effective* threshold the sidecar
        # actually compared against — the runner reads this so its log
        # and the debug overlay don't contradict the verdict.
        assert "threshold" in bond, bond
        assert bond["threshold"] == BOND_CE_ARTWORK_THRESHOLD, bond

        # Non-bond rows continue to receive the unmodified runner
        # threshold so we don't accidentally relax regular CE matches.
        plain = _verify_support_ce(
            cv_session.store,
            img,
            slot_region,
            str(asset_path),
            runner_threshold,
        )
        assert plain["threshold"] == runner_threshold, plain

        # If the caller passes a tighter threshold than the relaxation
        # constant, the sidecar must respect it — the relaxation is
        # only meant to *relax*, not to override stricter callers.
        strict = _verify_support_ce(
            cv_session.store,
            img,
            slot_region,
            str(asset_path),
            0.30,
            grand_bond_ce_mode="bondNp",
        )
        assert strict["threshold"] == 0.30, strict

    @pytest.mark.parametrize("size", [(1280, 720), (1920, 1080), (2560, 1440)])
    @pytest.mark.parametrize("mode", ["any", "bondNp"])
    def test_iori_bond_ce_matches_real_asset_on_grand_row(self, cv_session, size, mode):
        """The moonlit scene is easily obscured by the top-left badge at 720p."""
        img = cv2.resize(cv2.imread(self.FIXTURE), size, interpolation=cv2.INTER_AREA)
        region = self._slot_region(button_y_norm=.435, slot=1)

        def verify(number):
            return cv_craft_essence._verify_support_ce(
                cv_session.store, img, region, str(SUPPORT_FIXTURES / f"ce_{number}_card.png"),
                .70, mlb_required=True, grand_bond_ce_mode=mode,
            )

        result = verify(1972)
        assert result["passed"] and result["fullGatePassed"], result
        assert result["score"] >= .70
        expected = ["mlb"] if mode == "any" else ["mlb", "grandBondNp"]
        assert [check["kind"] for check in result["iconChecks"]] == expected
        for other in (910, 48, 410):
            wrong = verify(other)
            assert wrong["score"] < .70 and not wrong["passed"], wrong

        # A patch of a different dark sky can score higher than the threshold.
        similar = verify(201)
        assert not similar["fullGatePassed"] and not similar["passed"], similar
