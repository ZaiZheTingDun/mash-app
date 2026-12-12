import os
from pathlib import Path

import cv2
import mash_cv.battle.probes as cv_probes
import mash_cv.core.sampling as cv_sampling
import mash_cv.detection.elements as cv_elements
import numpy as np
import pytest
from mash_cv.core.templates import TemplateLoadError

from .cv_helpers import (
    _gradient_patch,
    _make_bgr_image,
    _save_image,
)


class TestFindElement:
    def test_missing_template_key(self, cv_session):
        img = _make_bgr_image(100, 100)
        with pytest.raises(TemplateLoadError, match="nonexistent"):
            cv_elements._find_element(
                cv_session.store, img, "nonexistent", {"x": 0, "y": 0, "w": 1, "h": 1}, 0.8
            )

    def test_finds_embedded_patch(self, cv_session):
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        patch = _gradient_patch(20)
        patch_3ch = cv2.merge([patch, patch, patch])
        img[80:100, 80:100] = patch_3ch

        cv_session.store.templates["grad"] = patch.copy()

        result = cv_elements._find_element(
            cv_session.store, img, "grad", {"x": 0, "y": 0, "w": 1, "h": 1}, 0.8
        )
        assert result["found"] is True
        assert 0.35 < result["x"] < 0.55
        assert 0.35 < result["y"] < 0.55

    def test_template_larger_than_roi(self, cv_session):
        img = _make_bgr_image(100, 100)
        big_tmpl = np.zeros((200, 200), dtype=np.uint8)
        cv_session.store.templates["big"] = big_tmpl

        result = cv_elements._find_element(
            cv_session.store, img, "big", {"x": 0, "y": 0, "w": 1, "h": 1}, 0.8
        )
        assert result["found"] is False

    def test_respects_region(self, cv_session):
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        patch = _gradient_patch(20)
        patch_3ch = cv2.merge([patch, patch, patch])
        img[10:30, 10:30] = patch_3ch

        cv_session.store.templates["patch"] = patch.copy()

        result = cv_elements._find_element(
            cv_session.store, img, "patch", {"x": 0.5, "y": 0.5, "w": 0.5, "h": 0.5}, 0.8
        )
        assert result["found"] is False

    def test_below_threshold(self, cv_session):
        img = _make_bgr_image(200, 200, bgr=(128, 128, 128))
        # A constant template makes CCOEFF_NORMED degenerate (zero
        # variance); OpenCV can report a perfect score on Windows.
        patch = _gradient_patch(20)
        cv_session.store.templates["gray"] = patch

        result = cv_elements._find_element(
            cv_session.store, img, "gray", {"x": 0, "y": 0, "w": 1, "h": 1}, 0.9999
        )
        assert result["found"] is False
        assert result["score"] < 0.9999

    def test_returns_region_for_match(self, cv_session):
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        patch = _gradient_patch(20)
        patch_3ch = cv2.merge([patch, patch, patch])
        img[40:60, 120:140] = patch_3ch
        cv_session.store.templates["patch"] = patch

        result = cv_elements._find_element(
            cv_session.store, img, "patch", {"x": 0, "y": 0, "w": 1, "h": 1}, 0.8
        )
        assert result["found"] is True
        assert 0.59 <= result["region"]["x"] <= 0.61
        assert 0.19 <= result["region"]["y"] <= 0.21
        assert result["region"]["w"] == pytest.approx(0.1)
        assert result["region"]["h"] == pytest.approx(0.1)

    def test_loaded_static_template_scales_to_downsampled_frame(self, cv_session, tmp_path):
        source = np.tile(np.linspace(0, 255, 40, dtype=np.uint8), (40, 1))
        template_path = tmp_path / "grad.png"
        _save_image(source, str(template_path))
        loaded = cv_session.store.load_templates(str(tmp_path))
        assert loaded["ok"] is True

        patch = cv2.resize(source, (20, 20), interpolation=cv2.INTER_AREA)
        patch_3ch = cv2.merge([patch, patch, patch])
        img = _make_bgr_image(1280, 720, bgr=(200, 200, 200))
        img[50:70, 100:120] = patch_3ch

        result = cv_elements._find_element(
            cv_session.store,
            img,
            "grad",
            {"x": 90 / 1280, "y": 45 / 720, "w": 30 / 1280, "h": 30 / 720},
            0.8,
        )
        assert result["found"] is True
        assert result["region"]["w"] == pytest.approx(20 / 1280)
        assert result["region"]["h"] == pytest.approx(20 / 720)

    @pytest.mark.parametrize("frame_width", (1920, 1280))
    def test_ap_recovery_new_cn_item_label_matches_current_ui(self, cv_session, frame_width):
        repo_root = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
        template_dir = os.path.join(
            repo_root,
            "src-tauri",
            "resources",
            "servers",
            "cn",
            "templates",
            "items",
        )
        image_path = os.path.join(
            os.path.dirname(__file__),
            "test_data",
            "screenshots",
            "ap_recovery_cn_new_item_label.png",
        )
        assert cv_session.store.load_templates(template_dir, key_prefix="items")["ok"] is True
        img = cv2.imread(image_path)
        assert img is not None
        if frame_width != img.shape[1]:
            frame_height = round(img.shape[0] * frame_width / img.shape[1])
            img = cv2.resize(img, (frame_width, frame_height), interpolation=cv2.INTER_AREA)

        region = {"x": 0.244, "y": 0.142, "w": 0.095, "h": 0.659}
        result = cv_elements._find_element(
            cv_session.store,
            img,
            "items/label_item_new",
            region,
            0.8,
            template_reference_width=1920,
        )

        assert result["found"] is True
        assert result["score"] >= 0.9

    def test_ap_recovery_enabled_filter_keeps_bright_row(self, cv_session):
        repo_root = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
        template_dir = os.path.join(
            repo_root,
            "src-tauri",
            "resources",
            "servers",
            "shared",
            "templates",
            "items",
        )
        image_path = os.path.join(
            os.path.dirname(__file__),
            "test_data",
            "screenshots",
            "ap_recovery_cn_enabled_row.png",
        )
        assert cv_session.store.load_templates(template_dir, key_prefix="items")["ok"] is True
        img = cv2.imread(image_path)
        assert img is not None

        result = cv_elements._find_element(
            cv_session.store,
            img,
            "items/item_apple_silver",
            {"x": 0.244, "y": 0.142, "w": 0.095, "h": 0.659},
            0.82,
            require_ap_recovery_enabled=True,
        )

        assert result["found"] is True
        assert result["apRecoveryRow"]["enabled"] is True
        assert result["apRecoveryRow"]["darkFraction"] < 0.55

    def test_ap_recovery_enabled_filter_rejects_dark_depleted_row(self, cv_session):
        repo_root = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
        template_dir = os.path.join(
            repo_root,
            "src-tauri",
            "resources",
            "servers",
            "shared",
            "templates",
            "items",
        )
        image_path = os.path.join(
            os.path.dirname(__file__),
            "test_data",
            "screenshots",
            "ap_recovery_jp_disabled_row.png",
        )
        assert cv_session.store.load_templates(template_dir, key_prefix="items")["ok"] is True
        img = cv2.imread(image_path)
        assert img is not None

        plain = cv_elements._find_element(
            cv_session.store,
            img,
            "items/item_apple_bronzed_cobalt",
            {"x": 0.244, "y": 0.142, "w": 0.095, "h": 0.659},
            0.82,
        )
        filtered = cv_elements._find_element(
            cv_session.store,
            img,
            "items/item_apple_bronzed_cobalt",
            {"x": 0.244, "y": 0.142, "w": 0.095, "h": 0.659},
            0.82,
            require_ap_recovery_enabled=True,
        )

        assert plain["found"] is True
        assert filtered["found"] is False
        assert filtered["apRecoveryRow"]["enabled"] is False
        assert filtered["apRecoveryRow"]["darkFraction"] >= 0.55

    @pytest.mark.parametrize(
        ("screenshot", "region"),
        (
            (
                "ap_recovery_cn_saint_quartz_dialog.png",
                {"x": 0.676, "y": 0.736, "w": 0.079, "h": 0.092},
            ),
            (
                "ap_recovery_cn_gold_dialog.png",
                {"x": 0.676, "y": 0.736, "w": 0.079, "h": 0.092},
            ),
            (
                "ap_recovery_cn_copper_dialog.png",
                {"x": 0.675, "y": 0.763, "w": 0.079, "h": 0.092},
            ),
            (
                "ap_recovery_cn_bronze_dialog.png",
                {"x": 0.675, "y": 0.763, "w": 0.079, "h": 0.092},
            ),
            (
                "ap_recovery_cn_silver_dialog.png",
                {"x": 0.675, "y": 0.763, "w": 0.079, "h": 0.092},
            ),
        ),
    )
    @pytest.mark.parametrize("size", [None, (1280, 720), (1600, 896)])
    def test_ap_recovery_dialog_button_matches_each_item_layout(self, cv_session, size, screenshot, region):
        repo_root = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
        template_dir = os.path.join(
            repo_root,
            "src-tauri",
            "resources",
            "servers",
            "shared",
            "templates",
        )
        image_path = os.path.join(
            os.path.dirname(__file__),
            "test_data",
            "screenshots",
            screenshot,
        )
        assert cv_session.store.load_templates(template_dir, key_prefix="shared")["ok"] is True
        img = cv2.imread(image_path)
        assert img is not None
        if size:
            img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)

        result = cv_elements._find_element(
            cv_session.store,
            img,
            "shared/button_dialog",
            region,
            0.8,
        )

        assert result["found"] is True
        assert result["score"] >= 0.8
        assert region["x"] <= result["x"] <= region["x"] + region["w"]
        assert region["y"] <= result["y"] <= region["y"] + region["h"]


class TestReadRegionLuma:
    def test_reads_bright_and_dark_regions(self):
        img = _make_bgr_image(100, 100, bgr=(0, 0, 0))
        img[0:50, 0:50] = (240, 240, 240)
        bright = cv_sampling._read_region_luma(img, {"x": 0.0, "y": 0.0, "w": 0.5, "h": 0.5})
        dark = cv_sampling._read_region_luma(img, {"x": 0.5, "y": 0.5, "w": 0.5, "h": 0.5})

        assert bright["ok"] is True
        assert dark["ok"] is True
        assert bright["meanLuma"] > 230.0
        assert dark["meanLuma"] < 10.0
        assert bright["meanSaturation"] < 1.0
        assert bright["meanValue"] > 230.0

    def test_cn_skill_use_screenshots_separate_used_and_confirm_states(self):
        screenshots_dir = Path(__file__).resolve().parent / "test_data" / "screenshots"
        use_path = screenshots_dir / "battle_skill_use_dialog_cn_confirm.png"
        used_path = screenshots_dir / "battle_skill_use_dialog_cn_already_used.png"

        use_img = cv2.imread(str(use_path))
        used_img = cv2.imread(str(used_path))
        assert use_img is not None
        assert used_img is not None

        region = {"x": 0.566, "y": 0.565, "w": 0.039, "h": 0.044}
        use_result = cv_sampling._read_region_luma(use_img, region)
        used_result = cv_sampling._read_region_luma(used_img, region)

        assert use_result["meanLuma"] > 210.0
        assert used_result["meanLuma"] < 210.0


class TestProbeSkillUseDialog:
    def test_missing_template_key_returns_error(self, cv_session):
        img = _make_bgr_image(100, 100)
        with pytest.raises(TemplateLoadError, match="missing"):
            cv_probes._probe_skill_use_dialog(
                cv_session.store,
                img,
                "missing",
                {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                0.8,
                {"x": 0.0, "y": 0.0, "w": 0.5, "h": 0.5},
            )

    @pytest.mark.parametrize("size", [None, (1280, 720), (1600, 896)])
    def test_cn_skill_use_screenshots_return_confirm_luma_on_same_probe(self, cv_session, size):
        repo_root = Path(__file__).resolve().parents[3]
        template_dir = repo_root / "src-tauri" / "resources" / "servers" / "cn" / "templates"
        screenshots_dir = Path(__file__).resolve().parent / "test_data" / "screenshots"
        use_path = screenshots_dir / "battle_skill_use_dialog_cn_confirm.png"
        used_path = screenshots_dir / "battle_skill_use_dialog_cn_already_used.png"

        assert cv_session.store.load_templates(str(template_dir))["ok"] is True
        dialog_region = {"x": 0.421, "y": 0.211, "w": 0.135, "h": 0.08}
        confirm_region = {"x": 0.566, "y": 0.565, "w": 0.039, "h": 0.044}

        use_img = cv2.imread(str(use_path))
        used_img = cv2.imread(str(used_path))
        if size:
            use_img = cv2.resize(use_img, size, interpolation=cv2.INTER_AREA)
            used_img = cv2.resize(used_img, size, interpolation=cv2.INTER_AREA)
        use_result = cv_probes._probe_skill_use_dialog(
            cv_session.store, use_img, "battle/dialog_skill_use", dialog_region, 0.8, confirm_region
        )
        used_result = cv_probes._probe_skill_use_dialog(
            cv_session.store, used_img, "battle/dialog_skill_use", dialog_region, 0.8, confirm_region
        )

        assert use_result["found"] is True
        assert used_result["found"] is True
        assert use_result["meanLuma"] > 210.0
        assert used_result["meanLuma"] < 210.0


class TestFindElementByName:
    def test_unknown_screen(self, cv_session):
        img = _make_bgr_image(100, 100)
        result = cv_elements._find_element_by_name(
            cv_session.ocr_service, cv_session.settings, cv_session.store, img, "NoSuch", "button"
        )
        assert result["found"] is False
        assert "unknown screen" in result["error"]

    def test_unknown_element(self, cv_session):
        cv_session.settings.config = {"screens": {"Foo": {"elements": {}}}}
        img = _make_bgr_image(100, 100)
        result = cv_elements._find_element_by_name(
            cv_session.ocr_service, cv_session.settings, cv_session.store, img, "Foo", "missing"
        )
        assert result["found"] is False
        assert "unknown element" in result["error"]

    def test_uses_config_region_and_threshold(self, cv_session):
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        patch = _gradient_patch(20)
        patch_3ch = cv2.merge([patch, patch, patch])
        img[40:60, 120:140] = patch_3ch

        cv_session.store.templates["patch"] = patch.copy()
        cv_session.settings.config = {
            "screens": {
                "Foo": {
                    "elements": {
                        "btn": {
                            "template": "patch",
                            "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                            "threshold": 0.8,
                        }
                    }
                }
            }
        }
        result = cv_elements._find_element_by_name(
            cv_session.ocr_service, cv_session.settings, cv_session.store, img, "Foo", "btn"
        )
        assert result["found"] is True

    def test_finds_variant_element_by_prefixed_name(self, cv_session):
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        patch = _gradient_patch(20)
        patch_3ch = cv2.merge([patch, patch, patch])
        img[40:60, 120:140] = patch_3ch

        cv_session.store.templates["patch"] = patch.copy()
        cv_session.settings.config = {
            "screens": {
                "Foo": {
                    "variants": {
                        "actionable": {
                            "elements": {
                                "btn": {
                                    "template": "patch",
                                    "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                                    "threshold": 0.8,
                                }
                            }
                        }
                    }
                }
            }
        }
        result = cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            img,
            "Foo",
            "variants.actionable.elements.btn",
        )
        assert result["found"] is True

    def test_finds_variant_detect_by_template_alias(self, cv_session):
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        patch = _gradient_patch(20)
        patch_3ch = cv2.merge([patch, patch, patch])
        img[40:60, 120:140] = patch_3ch

        cv_session.store.templates["patch"] = patch.copy()
        cv_session.settings.config = {
            "screens": {
                "Foo": {
                    "variants": {
                        "actionable": {
                            "detect": {
                                "template": "patch",
                                "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                                "threshold": 0.8,
                            }
                        }
                    }
                }
            }
        }
        result = cv_elements._find_element_by_name(
            cv_session.ocr_service, cv_session.settings, cv_session.store, img, "Foo", "patch"
        )
        assert result["found"] is True

    def test_cn_battle_action_menu_detects_real_capture(self, cv_session):
        repo_root = os.path.normpath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
        templates_dir = os.path.join(repo_root, "src-tauri", "resources", "servers", "cn", "templates")
        shared_templates_dir = os.path.join(
            repo_root, "src-tauri", "resources", "servers", "shared", "templates"
        )
        shared_cv_json = os.path.join(repo_root, "src-tauri", "resources", "servers", "shared", "cv.json")
        cv_json = os.path.join(repo_root, "src-tauri", "resources", "servers", "cn", "cv.json")
        screenshot = os.path.join(
            os.path.dirname(__file__),
            "test_data",
            "screenshots",
            "battle_action_menu_cn_real_capture.png",
        )
        if not (
            os.path.isdir(templates_dir)
            and os.path.isdir(shared_templates_dir)
            and os.path.isfile(shared_cv_json)
            and os.path.isfile(cv_json)
            and os.path.isfile(screenshot)
        ):
            pytest.skip("CN battle action menu resources not available")

        cv_session.store.load_templates(shared_templates_dir, key_prefix="shared")
        cv_session.store.load_templates(templates_dir, append=True)
        cv_session.settings.load_config(shared_cv_json)
        cv_session.settings.load_config(cv_json, merge=True)
        img = cv2.imread(screenshot)
        assert img is not None

        result = cv_elements._find_element_by_name(
            cv_session.ocr_service, cv_session.settings, cv_session.store, img, "Battle", "battle_action_menu"
        )
        assert result["found"] is True
        assert result["score"] >= 0.7

        scaled = cv2.resize(img, (1920, 1080), interpolation=cv2.INTER_AREA)
        scaled_result = cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            scaled,
            "Battle",
            "battle_action_menu",
        )
        assert scaled_result["found"] is True
        assert scaled_result["score"] >= 0.7

        hidden = img.copy()
        h, w = hidden.shape[:2]
        hidden[int(0.21 * h) : int(0.365 * h), int(0.859 * w) : int(0.937 * w)] = 0
        hidden_result = cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            hidden,
            "Battle",
            "battle_action_menu",
        )
        assert hidden_result["found"] is False

    @pytest.mark.parametrize("size", [(1280, 720), (1600, 904), (1920, 1080)])
    def test_cn_attack_button_detects_real_captures(self, cv_session, size):
        repo_root = os.path.normpath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
        templates_dir = os.path.join(repo_root, "src-tauri", "resources", "servers", "cn", "templates")
        shared_templates_dir = os.path.join(
            repo_root, "src-tauri", "resources", "servers", "shared", "templates"
        )
        shared_cv_json = os.path.join(repo_root, "src-tauri", "resources", "servers", "shared", "cv.json")
        cv_json = os.path.join(repo_root, "src-tauri", "resources", "servers", "cn", "cv.json")
        screenshots = [
            os.path.join(
                os.path.dirname(__file__),
                "test_data",
                "screenshots",
                "battle_attack_button_cn_six_enemies.png",
            ),
            os.path.join(
                os.path.dirname(__file__),
                "test_data",
                "screenshots",
                "battle_attack_button_cn_alt_layout.png",
            ),
        ]
        if not (
            os.path.isdir(templates_dir)
            and os.path.isdir(shared_templates_dir)
            and os.path.isfile(shared_cv_json)
            and os.path.isfile(cv_json)
            and all(os.path.isfile(path) for path in screenshots)
        ):
            pytest.skip("CN attack button resources not available")

        cv_session.store.load_templates(shared_templates_dir, key_prefix="shared")
        cv_session.store.load_templates(templates_dir, append=True)
        cv_session.settings.load_config(shared_cv_json)
        cv_session.settings.load_config(cv_json, merge=True)

        for screenshot in screenshots:
            img = cv2.imread(screenshot)
            assert img is not None

            result = cv_elements._find_element_by_name(
                cv_session.ocr_service, cv_session.settings, cv_session.store, img, "Battle", "attack_button"
            )
            assert result["found"] is True, screenshot
            assert result["score"] >= 0.75, screenshot

            scaled = cv2.resize(img, size, interpolation=cv2.INTER_AREA)
            scaled_result = cv_elements._find_element_by_name(
                cv_session.ocr_service,
                cv_session.settings,
                cv_session.store,
                scaled,
                "Battle",
                "attack_button",
            )
            assert scaled_result["found"] is True, screenshot
            assert scaled_result["score"] >= 0.75, screenshot
