import os

import cv2
import pytest

import mash_cv.battle.bond as cv_bond
import mash_cv.battle.scene as cv_scene
import mash_cv.core.templates as cv_templates
from mash_cv.digits import settings as digit_settings

from ..cv_helpers import BATTLE_SCENE_REGION, _make_bgr_image
from ..paths import CN_TEMPLATES, JP_TEMPLATES, SCREENSHOTS, TEST_TEMPLATES


class TestReadBattleScene:
    def _load_real_templates(self, cv_session):
        result = cv_session.store.load_templates(TEST_TEMPLATES)
        assert result["ok"] is True
        for key in ("text_battle_label", "digit_1", "digit_3"):
            assert key in cv_session.store.templates, f"missing template {key}"

        for digit in range(10):
            key = f"digit_{digit}"
            if key not in cv_session.store.templates:
                path = os.path.join(JP_TEMPLATES, "digit", f"digit_{digit}.png")
                cv_session.store.templates[key], _ = cv_templates._read_template_png(path)
                cv_session.store.static_template_keys.add(key)

    def test_returns_none_when_anchor_missing(self, cv_session):
        self._load_real_templates(cv_session)
        img = _make_bgr_image(2560, 1440)
        result = cv_scene._read_battle_scene(cv_session.digits, cv_session.store, img, BATTLE_SCENE_REGION)
        assert result == {"scene": None, "total": None}

    def test_model_mode_returns_model_result(self, cv_session, monkeypatch):

        monkeypatch.setattr(cv_session.digits, "digit_recognition_mode", "enabled")
        monkeypatch.setattr(
            cv_scene,
            "_read_battle_scene_legacy",
            lambda _store, _img, _region, _debug: {
                "scene": 1,
                "total": 3,
                "diagnostics": {"stripRegion": {"x": 0.6, "y": 0.0, "w": 0.1, "h": 0.1}},
            },
        )
        monkeypatch.setattr(
            cv_scene,
            "_read_battle_scene_model",
            lambda _img, _region: ((2, 3), {"candidates": []}),
        )

        result = cv_scene._read_battle_scene(
            cv_session.digits, cv_session.store, _make_bgr_image(320, 180), BATTLE_SCENE_REGION
        )

        assert result == {"scene": 2, "total": 3}

    def test_shadow_mode_returns_error_when_model_disagrees(self, cv_session, monkeypatch):

        monkeypatch.setattr(cv_session.digits, "digit_recognition_mode", "shadow")
        monkeypatch.setattr(
            cv_scene,
            "_read_battle_scene_legacy",
            lambda _store, _img, _region, _debug: {
                "scene": 1,
                "total": 3,
                "diagnostics": {"stripRegion": {"x": 0.6, "y": 0.0, "w": 0.1, "h": 0.1}},
            },
        )
        monkeypatch.setattr(
            cv_scene,
            "_read_battle_scene_model",
            lambda _img, _region: ((2, 3), {"candidates": []}),
        )

        result = cv_scene._read_battle_scene(
            cv_session.digits, cv_session.store, _make_bgr_image(320, 180), BATTLE_SCENE_REGION
        )

        assert result["scene"] is None
        assert result["total"] is None
        assert "图像识别影子模式不一致" in result["error"]

    def test_battle_screenshot_reads_one_of_three(self, cv_session):
        self._load_real_templates(cv_session)
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/scene/wave_1_of_3.png"))
        assert img is not None
        result = cv_scene._read_battle_scene(cv_session.digits, cv_session.store, img, BATTLE_SCENE_REGION)
        assert result == {"scene": 1, "total": 3}

    def test_battle_screenshot_reads_one_of_three_with_sequence_mode(self, cv_session, monkeypatch):

        self._load_real_templates(cv_session)
        monkeypatch.setattr(cv_session.digits, "sequence_recognition_mode", "enabled")
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/scene/wave_1_of_3.png"))
        assert img is not None
        for frame in (img, cv2.resize(img, (1920, 1080), interpolation=cv2.INTER_AREA)):
            assert cv_scene._read_battle_scene(
                cv_session.digits, cv_session.store, frame, BATTLE_SCENE_REGION
            ) == {
                "scene": 1,
                "total": 3,
            }

    def test_battle_screenshot_reads_one_of_three_when_downsampled(self, cv_session):
        self._load_real_templates(cv_session)
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/scene/wave_1_of_3.png"))
        assert img is not None
        downsampled = cv2.resize(
            img,
            (img.shape[1] // 2, img.shape[0] // 2),
            interpolation=cv2.INTER_AREA,
        )
        result = cv_scene._read_battle_scene(
            cv_session.digits, cv_session.store, downsampled, BATTLE_SCENE_REGION
        )
        assert result == {"scene": 1, "total": 3}

    def test_jp_three_of_three_trims_false_leading_one(self, cv_session):
        """A JP HUD seam must not turn the real ``3/3`` into ``13/3``."""
        cv_session.store.load_templates(JP_TEMPLATES)
        roi = cv2.imread(
            os.path.join(
                SCREENSHOTS,
                "battle/scene/jp_wave_3_of_3.png",
            )
        )
        assert roi is not None, "battle/scene/jp_wave_3_of_3.png fixture missing"

        img = _make_bgr_image(1920, 1080)
        rx = int(BATTLE_SCENE_REGION["x"] * img.shape[1])
        ry = int(BATTLE_SCENE_REGION["y"] * img.shape[0])
        rw = int(BATTLE_SCENE_REGION["w"] * img.shape[1])
        rh = int(BATTLE_SCENE_REGION["h"] * img.shape[0])
        assert roi.shape[:2] == (rh, rw)
        img[ry : ry + rh, rx : rx + rw] = roi

        result = cv_scene._read_battle_scene(
            cv_session.digits, cv_session.store, img, BATTLE_SCENE_REGION, debug=True
        )
        assert result["scene"] == 3, result
        assert result["total"] == 3, result

    def test_np_selection_preserves_visible_battle_counter(self, cv_session):
        # The NP selection screen still shows BATTLE 1/2 in the HUD.
        self._load_real_templates(cv_session)
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/np/selection_wave_1_of_2.png"))
        assert img is not None
        result = cv_scene._read_battle_scene(cv_session.digits, cv_session.store, img, BATTLE_SCENE_REGION)
        assert result == {"scene": 1, "total": 2}

    def test_cohesion_trim_drops_stray_digit_on_outer_edge(self, cv_session):
        """Synthesize a strip with a real ``BATTLE 1/3`` reading plus a
        spurious extra digit pasted on the outer right edge of the
        n-cluster. The stray sits close enough that the largest x-gap is
        still the slash (so the m/n split lands correctly), but its gap
        to the real ``3`` exceeds the cohesion-trim threshold and must
        be removed by ``_trim_right``. Without the trim the function
        would return ``total=33`` instead of ``total=3``."""
        self._load_real_templates(cv_session)

        label = cv_session.store.templates["text_battle_label"]
        d1 = cv_session.store.templates["digit_1"]
        d3 = cv_session.store.templates["digit_3"]

        img = _make_bgr_image(2560, 1440)
        rx = int(BATTLE_SCENE_REGION["x"] * 2560)
        ry = int(BATTLE_SCENE_REGION["y"] * 1440)

        # Use the average digit width as the unit for spacing decisions
        # (mirrors the in-function logic).
        avg_w = (d1.shape[1] + d3.shape[1]) / 2.0
        kerning_gap = max(1, int(avg_w * 0.15))  # within-number kerning
        slash_gap = max(2, int(avg_w * 0.85))  # > kerning, the m/n split
        # Strictly between cohesion threshold (0.6) and slash gap (0.85).
        # This is what makes the stray a "spurious neighbour" rather than
        # a separator the splitter could latch on to.
        outer_stray_gap = max(2, int(avg_w * 0.7))

        y = ry + 8
        cursor_x = rx + 6

        def _paste(tmpl, x_at):
            h, w = tmpl.shape[:2]
            tmpl_bgr = cv2.merge([tmpl, tmpl, tmpl])
            img[y : y + h, x_at : x_at + w] = tmpl_bgr
            return x_at + w

        cursor_x = _paste(label, cursor_x) + kerning_gap
        cursor_x = _paste(d1, cursor_x) + slash_gap
        cursor_x = _paste(d3, cursor_x) + outer_stray_gap
        # Stray digit_3 — would parse as ``total=33`` without the trim.
        cursor_x = _paste(d3, cursor_x)
        assert cursor_x < rx + int(BATTLE_SCENE_REGION["w"] * 2560), (
            "synthesized strip overflows BATTLE_SCENE_REGION"
        )

        result = cv_scene._read_battle_scene(
            cv_session.digits, cv_session.store, img, BATTLE_SCENE_REGION, debug=True
        )
        assert result["scene"] == 1, result
        assert result["total"] == 3, result
        diag = result["diagnostics"]
        assert diag["failReason"] is None, diag
        assert diag["trimmedRight"] == 1, diag
        assert diag["trimmedLeft"] == 0, diag

    @pytest.mark.skipif(
        not os.path.isdir(CN_TEMPLATES),
        reason="CN production templates dir not available",
    )
    def test_cn_battle_scene_reads_two_of_three(self, cv_session):
        """The vertical seam next to the CN label must not turn ``2/3`` into ``12/3``."""
        cv_session.store.templates.clear()
        cv_session.store.load_templates(CN_TEMPLATES)
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/scene/cn_wave_counter.png"))
        assert img is not None, "battle/scene/cn_wave_counter.png fixture missing"

        assert cv_scene._read_battle_scene(cv_session.digits, cv_session.store, img, BATTLE_SCENE_REGION) == {
            "scene": 2,
            "total": 3,
        }

    def test_battle_scene_uses_fixed_pixel_band_at_1080p(self):

        # The left digit ends at x=1350, one pixel past the anchor-relative band.
        digits = [(56, 1, 0.9, 19, 27, 24), (100, 3, 0.9, 19, 27, 24)]
        result = cv_scene._partition_battle_scene_digits(
            digits, label_x=1180, label_width=95, image_size=(1920, 1080)
        )

        assert result == (digits, 1)

    @pytest.mark.parametrize(
        ("width", "offset"),
        [(1920, 0), (1920, 12), (1952, 0), (1952, 12), (2240, 0), (2304, 0), (2560, 0)],
    )
    def test_cn_battle_scene_reads_one_of_three_with_an_extra_digit_near_the_label(
        self, cv_session, width, offset
    ):
        cv_session.store.load_templates(CN_TEMPLATES)
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/np/cn_gauge_120_60_90.jpg"))
        assert img is not None
        if width != img.shape[1]:
            height = round(img.shape[0] * width / img.shape[1])
            img = cv2.resize(img, (width, height), interpolation=cv2.INTER_CUBIC)
        if offset:
            img[:, offset:] = img[:, :-offset].copy()

        assert cv_scene._read_battle_scene(cv_session.digits, cv_session.store, img, BATTLE_SCENE_REGION) == {
            "scene": 1,
            "total": 3,
        }

    @pytest.mark.skipif(
        not os.path.isdir(CN_TEMPLATES),
        reason="CN production templates dir not available",
    )
    def test_cn_battle_scene_model_and_shadow_modes_read_two_of_three(self, cv_session, monkeypatch):

        cv_session.store.templates.clear()
        cv_session.store.load_templates(CN_TEMPLATES)
        img = cv2.imread(os.path.join(SCREENSHOTS, "battle/scene/cn_wave_counter.png"))
        assert img is not None

        monkeypatch.setattr(cv_session.digits, "digit_recognition_mode", "enabled")
        assert cv_scene._read_battle_scene(cv_session.digits, cv_session.store, img, BATTLE_SCENE_REGION) == {
            "scene": 2,
            "total": 3,
        }

        monkeypatch.setattr(cv_session.digits, "digit_recognition_mode", "shadow")
        assert cv_scene._read_battle_scene(cv_session.digits, cv_session.store, img, BATTLE_SCENE_REGION) == {
            "scene": 2,
            "total": 3,
        }

    def test_cn_battle_scene_reads_two_of_two_against_bright_background(self, cv_session, monkeypatch):

        def unexpected_model():
            pytest.fail("template recognition should read both digits directly")

        monkeypatch.setattr(digit_settings, "get_digit_classifier", unexpected_model)

        cv_session.store.load_templates(CN_TEMPLATES)
        hud = cv2.imread(
            os.path.join(
                SCREENSHOTS,
                "battle/scene/cn_wave_2_of_2_moon.png",
            )
        )
        assert hud is not None
        frame = _make_bgr_image(1920, 1080)
        x = int(BATTLE_SCENE_REGION["x"] * frame.shape[1])
        height, width = hud.shape[:2]
        frame[:height, x : x + width] = hud

        assert cv_scene._read_battle_scene(
            cv_session.digits, cv_session.store, frame, BATTLE_SCENE_REGION
        ) == {
            "scene": 2,
            "total": 2,
        }


def test_bond_servant_match_prefers_exact_variant_over_perfect_substring(cv_session, monkeypatch):

    monkeypatch.setattr(
        cv_session.catalogs,
        "load_servant_catalog",
        lambda: [
            {"nameCN": "贞德〔Alter〕", "id": 1},
            {"nameCN": "贞德·Alter·Santa·Lily", "id": 2},
        ],
    )
    result = cv_bond._best_servant_match(cv_session.catalogs, "贞德·Alter·Santa·Lily", "nameCN")
    assert result["id"] == 2
    assert result["score"] == 1.0


def test_bond_servant_name_drops_result_page_text_behind_the_overlay():
    # Read from a real capture: the bond gain of the page underneath ends the row.
    for tail in ("×20获得5,436(+13,218)", "。×20获得6(+13,218)", "×40获得"):
        name = cv_bond._extract_bond_servant_name(f"从者币（贞德〔Alter〕）{tail}", ["从者币"])
        assert cv_bond._bond_normalize_text(name) == "贞德alter"
