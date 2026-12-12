import os
import cv2
import pytest
import mash_cv
from .cv_helpers import (
    BATTLE_SCENE_REGION,
    _PROD_CN_TEMPLATES_DIR,
    _PROD_TEMPLATES_DIR,
    _TEST_SCREENSHOTS_DIR,
    _TEST_TEMPLATES_DIR,
    _make_bgr_image,
)

pytestmark = pytest.mark.usefixtures("clean_cv")


class TestReadBattleScene:
    def _load_real_templates(self):
        result = mash_cv._load_templates(_TEST_TEMPLATES_DIR)
        assert result["ok"] is True
        for key in ("text_battle_label", "digit_1", "digit_3"):
            assert key in mash_cv.templates, f"missing template {key}"
        from mash_cv import cv as cv_module
        for digit in range(10):
            key = f"digit_{digit}"
            if key not in mash_cv.templates:
                path = os.path.join(_PROD_TEMPLATES_DIR, "digit", f"digit_{digit}.png")
                mash_cv.templates[key], _ = cv_module._read_template_png(path)
                cv_module.static_template_keys.add(key)

    def test_returns_none_when_anchor_missing(self):
        self._load_real_templates()
        img = _make_bgr_image(2560, 1440)
        result = mash_cv._read_battle_scene(img, BATTLE_SCENE_REGION)
        assert result == {"scene": None, "total": None}

    def test_model_mode_returns_model_result(self, monkeypatch):
        from mash_cv import cv as _cv_module

        monkeypatch.setattr(_cv_module, "_digit_recognition_mode", "enabled")
        monkeypatch.setattr(
            _cv_module,
            "_read_battle_scene_legacy",
            lambda _img, _region, _debug: {
                "scene": 1,
                "total": 3,
                "diagnostics": {"stripRegion": {"x": 0.6, "y": 0.0, "w": 0.1, "h": 0.1}},
            },
        )
        monkeypatch.setattr(
            _cv_module,
            "_read_battle_scene_model",
            lambda _img, _region: ((2, 3), {"candidates": []}),
        )

        result = _cv_module._read_battle_scene(
            _make_bgr_image(320, 180), BATTLE_SCENE_REGION
        )

        assert result == {"scene": 2, "total": 3}

    def test_shadow_mode_returns_error_when_model_disagrees(self, monkeypatch):
        from mash_cv import cv as _cv_module

        monkeypatch.setattr(_cv_module, "_digit_recognition_mode", "shadow")
        monkeypatch.setattr(
            _cv_module,
            "_read_battle_scene_legacy",
            lambda _img, _region, _debug: {
                "scene": 1,
                "total": 3,
                "diagnostics": {"stripRegion": {"x": 0.6, "y": 0.0, "w": 0.1, "h": 0.1}},
            },
        )
        monkeypatch.setattr(
            _cv_module,
            "_read_battle_scene_model",
            lambda _img, _region: ((2, 3), {"candidates": []}),
        )

        result = _cv_module._read_battle_scene(
            _make_bgr_image(320, 180), BATTLE_SCENE_REGION
        )

        assert result["scene"] is None
        assert result["total"] is None
        assert "图像识别影子模式不一致" in result["error"]

    def test_battle_screenshot_reads_one_of_three(self):
        self._load_real_templates()
        img = cv2.imread(os.path.join(_TEST_SCREENSHOTS_DIR, "battle.png"))
        assert img is not None
        result = mash_cv._read_battle_scene(img, BATTLE_SCENE_REGION)
        assert result == {"scene": 1, "total": 3}

    def test_battle_screenshot_reads_one_of_three_with_sequence_mode(self, monkeypatch):
        from mash_cv import cv as _cv_module

        self._load_real_templates()
        monkeypatch.setattr(_cv_module, "_sequence_recognition_mode", "enabled")
        img = cv2.imread(os.path.join(_TEST_SCREENSHOTS_DIR, "battle.png"))
        assert img is not None
        for frame in (img, cv2.resize(img, (1920, 1080), interpolation=cv2.INTER_AREA)):
            assert mash_cv._read_battle_scene(frame, BATTLE_SCENE_REGION) == {
                "scene": 1,
                "total": 3,
            }

    def test_battle_screenshot_reads_one_of_three_when_downsampled(self):
        self._load_real_templates()
        img = cv2.imread(os.path.join(_TEST_SCREENSHOTS_DIR, "battle.png"))
        assert img is not None
        downsampled = cv2.resize(
            img,
            (img.shape[1] // 2, img.shape[0] // 2),
            interpolation=cv2.INTER_AREA,
        )
        result = mash_cv._read_battle_scene(downsampled, BATTLE_SCENE_REGION)
        assert result == {"scene": 1, "total": 3}

    def test_jp_three_of_three_trims_false_leading_one(self):
        """A JP HUD seam must not turn the real ``3/3`` into ``13/3``."""
        mash_cv._load_templates(_PROD_TEMPLATES_DIR)
        roi = cv2.imread(
            os.path.join(
                _TEST_SCREENSHOTS_DIR,
                "battle_scene_jp_three_of_three.png",
            )
        )
        assert roi is not None, "battle_scene_jp_three_of_three.png fixture missing"

        img = _make_bgr_image(1920, 1080)
        rx = int(BATTLE_SCENE_REGION["x"] * img.shape[1])
        ry = int(BATTLE_SCENE_REGION["y"] * img.shape[0])
        rw = int(BATTLE_SCENE_REGION["w"] * img.shape[1])
        rh = int(BATTLE_SCENE_REGION["h"] * img.shape[0])
        assert roi.shape[:2] == (rh, rw)
        img[ry : ry + rh, rx : rx + rw] = roi

        result = mash_cv._read_battle_scene(img, BATTLE_SCENE_REGION, debug=True)
        assert result["scene"] == 3, result
        assert result["total"] == 3, result

    def test_np_selection_preserves_visible_battle_counter(self):
        # The NP selection screen still shows BATTLE 1/2 in the HUD.
        self._load_real_templates()
        img = cv2.imread(os.path.join(_TEST_SCREENSHOTS_DIR, "battle_np.png"))
        assert img is not None
        result = mash_cv._read_battle_scene(img, BATTLE_SCENE_REGION)
        assert result == {"scene": 1, "total": 2}

    def test_cohesion_trim_drops_stray_digit_on_outer_edge(self):
        """Synthesize a strip with a real ``BATTLE 1/3`` reading plus a
        spurious extra digit pasted on the outer right edge of the
        n-cluster. The stray sits close enough that the largest x-gap is
        still the slash (so the m/n split lands correctly), but its gap
        to the real ``3`` exceeds the cohesion-trim threshold and must
        be removed by ``_trim_right``. Without the trim the function
        would return ``total=33`` instead of ``total=3``."""
        self._load_real_templates()

        label = mash_cv.templates["text_battle_label"]
        d1 = mash_cv.templates["digit_1"]
        d3 = mash_cv.templates["digit_3"]

        img = _make_bgr_image(2560, 1440)
        rx = int(BATTLE_SCENE_REGION["x"] * 2560)
        ry = int(BATTLE_SCENE_REGION["y"] * 1440)

        # Use the average digit width as the unit for spacing decisions
        # (mirrors the in-function logic).
        avg_w = (d1.shape[1] + d3.shape[1]) / 2.0
        kerning_gap = max(1, int(avg_w * 0.15))   # within-number kerning
        slash_gap = max(2, int(avg_w * 0.85))     # > kerning, the m/n split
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

        result = mash_cv._read_battle_scene(img, BATTLE_SCENE_REGION, debug=True)
        assert result["scene"] == 1, result
        assert result["total"] == 3, result
        diag = result["diagnostics"]
        assert diag["failReason"] is None, diag
        assert diag["trimmedRight"] == 1, diag
        assert diag["trimmedLeft"] == 0, diag

    @pytest.mark.skipif(
        not os.path.isdir(_PROD_CN_TEMPLATES_DIR),
        reason="CN production templates dir not available",
    )
    def test_cn_battle_scene_reads_two_of_three(self):
        """The vertical seam next to the CN label must not turn ``2/3`` into ``12/3``."""
        mash_cv.templates.clear()
        mash_cv._load_templates(_PROD_CN_TEMPLATES_DIR)
        img = cv2.imread(
            os.path.join(_TEST_SCREENSHOTS_DIR, "battle_scene_cn.png")
        )
        assert img is not None, "battle_scene_cn.png fixture missing"

        assert mash_cv._read_battle_scene(img, BATTLE_SCENE_REGION) == {
            "scene": 2,
            "total": 3,
        }

    def test_battle_scene_uses_fixed_pixel_band_at_1080p(self):
        from mash_cv import cv

        # The left digit ends at x=1350, one pixel past the anchor-relative band.
        digits = [(56, 1, 0.9, 19, 27, 24), (100, 3, 0.9, 19, 27, 24)]
        result = cv._partition_battle_scene_digits(
            digits, label_x=1180, label_width=95, image_size=(1920, 1080)
        )

        assert result == (digits, 1)

    @pytest.mark.parametrize(
        ("width", "offset"),
        [(1920, 0), (1920, 12), (1952, 0), (1952, 12), (2240, 0), (2304, 0), (2560, 0)],
    )
    def test_cn_battle_scene_reads_one_of_three_with_an_extra_digit_near_the_label(self, width, offset):
        mash_cv._load_templates(_PROD_CN_TEMPLATES_DIR)
        img = cv2.imread(os.path.join(_TEST_SCREENSHOTS_DIR, "battle_np_gauge_cn_120_60_90.jpg"))
        assert img is not None
        if width != img.shape[1]:
            height = round(img.shape[0] * width / img.shape[1])
            img = cv2.resize(img, (width, height), interpolation=cv2.INTER_CUBIC)
        if offset:
            img[:, offset:] = img[:, :-offset].copy()

        assert mash_cv._read_battle_scene(img, BATTLE_SCENE_REGION) == {
            "scene": 1,
            "total": 3,
        }

    @pytest.mark.skipif(
        not os.path.isdir(_PROD_CN_TEMPLATES_DIR),
        reason="CN production templates dir not available",
    )
    def test_cn_battle_scene_model_and_shadow_modes_read_two_of_three(
        self, monkeypatch
    ):
        from mash_cv import cv as _cv_module

        _cv_module.templates.clear()
        _cv_module._load_templates(_PROD_CN_TEMPLATES_DIR)
        img = cv2.imread(os.path.join(_TEST_SCREENSHOTS_DIR, "battle_scene_cn.png"))
        assert img is not None

        monkeypatch.setattr(_cv_module, "_digit_recognition_mode", "enabled")
        assert _cv_module._read_battle_scene(img, BATTLE_SCENE_REGION) == {
            "scene": 2,
            "total": 3,
        }

        monkeypatch.setattr(_cv_module, "_digit_recognition_mode", "shadow")
        assert _cv_module._read_battle_scene(img, BATTLE_SCENE_REGION) == {
            "scene": 2,
            "total": 3,
        }

    def test_cn_battle_scene_reads_two_of_two_against_bright_background(self, monkeypatch):
        from mash_cv import cv

        def unexpected_model():
            pytest.fail("template recognition should read both digits directly")

        monkeypatch.setattr(cv, "get_digit_classifier", unexpected_model)

        mash_cv._load_templates(_PROD_CN_TEMPLATES_DIR)
        hud = cv2.imread(os.path.join(
            _TEST_SCREENSHOTS_DIR, "battle_scene_cn_two_of_two_moon.png",
        ))
        assert hud is not None
        frame = _make_bgr_image(1920, 1080)
        x = int(BATTLE_SCENE_REGION["x"] * frame.shape[1])
        height, width = hud.shape[:2]
        frame[:height, x:x + width] = hud

        assert mash_cv._read_battle_scene(frame, BATTLE_SCENE_REGION) == {
            "scene": 2,
            "total": 2,
        }


def test_bond_servant_match_prefers_exact_variant_over_perfect_substring(monkeypatch):
    from mash_cv import cv
    monkeypatch.setattr(cv, "_load_servant_catalog", lambda: [
        {"nameCN": "贞德〔Alter〕", "id": 1},
        {"nameCN": "贞德·Alter·Santa·Lily", "id": 2},
    ])
    result = cv._best_servant_match("贞德·Alter·Santa·Lily", "nameCN")
    assert result["id"] == 2
    assert result["score"] == 1.0
