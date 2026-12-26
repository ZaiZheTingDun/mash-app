import json
import os

import cv2
import mash_cv.battle.bond as cv_bond
import mash_cv.detection.elements as cv_elements
import mash_cv.detection.screen as cv_screen
import numpy as np
import pytest
from mash_cv.core.session import CvSession
from mash_cv.core.templates import TemplateLoadError

from ..cv_helpers import _gradient_patch, _make_bgr_image, _save_image
from ..paths import DATA_DIR, SCREENSHOTS, SERVERS


def _load_screen_assets(cv_session, server="cn"):
    resources = SERVERS
    cv_session.store.load_templates(str(resources / "shared/templates"), key_prefix="shared")
    cv_session.store.load_templates(str(resources / server / "templates"), append=True)
    cv_session.settings.load_config(str(resources / "shared/cv.json"))
    cv_session.settings.load_config(str(resources / server / "cv.json"), merge=True)


@pytest.mark.parametrize("size", [(1920, 1080), (1600, 896), (1280, 720), (2560, 1440)])
def test_jp_network_retry_at_different_resolutions(cv_session, size):
    _load_screen_assets(cv_session, "jp")
    image = cv2.imread(str(SCREENSHOTS / "battle_result/jp_network_retry.png"))
    image = cv2.resize(image, size, interpolation=cv2.INTER_AREA)
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == "NetworkRetry"


def test_jp_network_retry_takes_priority_over_background(cv_session):
    _load_screen_assets(cv_session, "jp")
    image = cv2.imread(str(SCREENSHOTS / "battle_result/jp_network_retry.png"))
    background = cv2.imread(str(SCREENSHOTS / "ap_recovery/jp_disabled_row.png"))
    background = cv2.resize(background, (1920, 1080), interpolation=cv2.INTER_AREA)
    image[:200] = background[:200]
    background_only = cv_screen._detect_screen(cv_session.settings, cv_session.store, image, ["APRecovery"])
    assert background_only["screen"] == "APRecovery"
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == "NetworkRetry"


@pytest.mark.parametrize("missing", ["message", "button"])
def test_jp_network_retry_requires_both_message_and_button(cv_session, missing):
    _load_screen_assets(cv_session, "jp")
    image = cv2.imread(str(SCREENSHOTS / "battle_result/jp_network_retry.png"))
    if missing == "message":
        image[:540] = 0
    else:
        image[540:] = 0
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] != "NetworkRetry"


@pytest.mark.parametrize(
    ("server", "fixture"),
    [
        ("cn", SCREENSHOTS / "ap_recovery/cn_new_item_label.png"),
        ("jp", SCREENSHOTS / "ap_recovery/jp_disabled_row.png"),
        ("tw", DATA_DIR / "tw/ap_recovery.jpg"),
    ],
)
def test_ap_recovery_list_has_priority_over_background_screens(cv_session, server, fixture):
    _load_screen_assets(cv_session, server)
    screens = cv_session.settings.config["screens"]
    priority = screens["APRecovery"]["detect"].get("priority", 0)
    for background in ("Battle", "BattleResultContinue"):
        assert priority > screens[background]["detect"].get("priority", 0)
    image = cv2.resize(cv2.imread(str(fixture)), (1920, 1080), interpolation=cv2.INTER_AREA)
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == "APRecovery"


@pytest.mark.parametrize("item", ["gold", "silver", "bronze", "copper", "saint_quartz"])
@pytest.mark.parametrize("size", [(1920, 1080), (1600, 896), (1280, 720), (768, 432)])
def test_ap_recovery_confirmation_covers_the_battle_hud(cv_session, item, size):
    _load_screen_assets(cv_session)
    image = cv2.imread(str(SCREENSHOTS / f"ap_recovery/cn_{item}_dialog.png"))
    # At 768×432 the background battle scores higher than the visible gold apple dialog title.
    image = cv2.resize(image, size, interpolation=cv2.INTER_AREA)
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == "APRecovery"


def test_battle_without_ap_recovery_dialog_still_routes_to_battle(cv_session):
    _load_screen_assets(cv_session)
    image = cv2.imread(str(SCREENSHOTS / "battle/scene/cn_wave_counter.png"))
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == "Battle"


@pytest.mark.parametrize(
    ("capture", "expected"),
    [
        ("cn_bond_level_up_10.jpg", "BattleResultBondLevelUp"),
        ("cn_exp_level_up.png", "BattleResultExpLevelUp"),
    ],
)
def test_cn_battle_background_during_result_transition(cv_session, capture, expected):
    _load_screen_assets(cv_session)
    settings, store = cv_session.settings, cv_session.store
    detect = settings.config["screens"]["Battle"]["detect"]
    rule = detect.pop("labelLuma")
    image = cv2.imread(str(SCREENSHOTS / "battle_result" / capture))
    assert cv_screen._detect_screen(settings, store, image)["screen"] == expected
    # Keep only the real, dimmed HUD to simulate the overlay disappearing.
    transition = np.zeros_like(image)
    height = round(image.shape[0] * detect["region"]["h"])
    transition[:height] = image[:height]
    assert cv_screen._detect_screen(settings, store, transition)["screen"] == "Battle"
    detect["labelLuma"] = rule
    assert cv_screen._detect_screen(settings, store, transition)["screen"] == "Unknown"


@pytest.mark.parametrize(
    "size", [(1280, 720), (1600, 896), (1600, 900), (1600, 904), (1920, 1080), (2560, 1440)]
)
def test_cn_battle_label_luma_rejects_only_the_dimmed_candidate(cv_session, size):
    _load_screen_assets(cv_session)
    settings, store = cv_session.settings, cv_session.store
    for path, expected in [
        ("battle/cards/cn_command_crit.jpg", "Attack"),
        ("battle_result/cn_exp_level_up.png", "BattleResultExpLevelUp"),
        ("battle_result/cn_bond_level_up_10.jpg", "BattleResultBondLevelUp"),
        ("battle/scene/cn_wave_counter.png", "Battle"),
    ]:
        image = cv2.resize(cv2.imread(str(SCREENSHOTS / path)), size, interpolation=cv2.INTER_AREA)
        result = cv_screen._detect_screen(settings, store, image)
        assert result["screen"] == expected, path
        assert result == cv_screen._detect_screen(settings, store, image, [expected])
        if expected != "Battle":
            assert cv_screen._detect_screen(settings, store, image, ["Battle"])["screen"] == "Unknown"


@pytest.mark.parametrize("luma", [119, 120, 121])
def test_battle_label_luma_checks_only_matched_strokes(cv_session, luma):
    settings, store = cv_session.settings, cv_session.store
    detect = {"template": "label", "threshold": 0.8}
    settings.config = {"screens": {"Battle": {"detect": detect}}}
    store.templates["label"] = np.array([[0, 0, 180], [180, 0, 180]], dtype=np.uint8)
    frame = np.zeros((12, 16, 3), dtype=np.uint8)
    frame[3:5, 6:9][store.templates["label"] > 0] = luma
    original = cv_screen._detect_screen(settings, store, frame)
    assert original["screen"] == "Battle"
    detect["labelLuma"] = {"templateThreshold": 120, "minMean": 120}
    result = cv_screen._detect_screen(settings, store, frame)
    assert result == (original if luma >= 120 else {"screen": "Unknown", "score": 0.0})
    assert cv_screen._detect_screen(settings, store, np.full_like(frame, 255))["screen"] == "Unknown"


def test_battle_label_luma_unavailable_keeps_template_score(cv_session, monkeypatch):
    _load_screen_assets(cv_session)
    settings, store = cv_session.settings, cv_session.store
    detect = settings.config["screens"]["Battle"]["detect"]
    rule = detect.pop("labelLuma")
    frame = cv2.imread(str(SCREENSHOTS / "battle_result/cn_bond_level_up_10.jpg"))
    original = cv_screen._detect_screen(settings, store, frame, ["Battle"])
    assert original["screen"] == "Battle"
    for invalid in [None, {}, "bad", {**rule, "minMean": 256}, {**rule, "templateThreshold": 255}]:
        detect["labelLuma"] = invalid
        assert cv_screen._detect_screen(settings, store, frame, ["Battle"]) == original

    detect["labelLuma"] = rule
    match = store.match_template_region

    def misaligned_match(*args):
        result = match(*args)
        result["region"]["w"] *= 0.5
        return result

    monkeypatch.setattr(store, "match_template_region", misaligned_match)
    assert cv_screen._detect_screen(settings, store, frame, ["Battle"]) == original


@pytest.mark.parametrize(
    ("server", "path"),
    [("jp", SCREENSHOTS / "battle/scene/wave_1_of_3.png"), ("tw", DATA_DIR / "tw/battle_wave_2.jpg")],
)
def test_cn_battle_label_luma_is_session_local(cv_session, server, path):
    _load_screen_assets(cv_session)
    other = CvSession()
    try:
        _load_screen_assets(other, server)
        dim = cv2.convertScaleAbs(cv2.imread(str(path)), alpha=0.4)
        assert cv_screen._detect_screen(other.settings, other.store, dim, ["Battle"])["screen"] == "Battle"
        cn = cv2.imread(str(SCREENSHOTS / "battle_result/cn_bond_level_up_10.jpg"))
        result = cv_screen._detect_screen(cv_session.settings, cv_session.store, cn, ["Battle"])
        assert result["screen"] == "Unknown"
    finally:
        other.close()


@pytest.mark.parametrize(
    "size", [(2560, 1440), (1920, 1080), (1600, 896), (1280, 720), (854, 480), (768, 432)]
)
def test_servant_inventory_full_dialog_is_detected(cv_session, size):
    _load_screen_assets(cv_session)
    image = cv2.imread(str(SCREENSHOTS / "battle_result/cn_servant_inventory_full.png"))
    image = cv2.resize(image, size, interpolation=cv2.INTER_AREA)
    result = cv_screen._detect_screen(cv_session.settings, cv_session.store, image)
    assert result["screen"] == "ServantInventoryFull"


def test_servant_inventory_full_takes_priority_over_a_visible_repeat_button(cv_session):
    _load_screen_assets(cv_session)
    image = cv2.imread(str(SCREENSHOTS / "battle_result/cn_servant_inventory_full.png"))
    image = cv2.resize(image, (2560, 1440))
    # Give the background a perfect match, even stronger than the scaled dialog title.
    button = cv2.imread(str(SERVERS / "cn/templates/battle-result/text_battle_result_continue.png"))
    h, w = button.shape[:2]
    image[1130:1130 + h, 1520:1520 + w] = button
    result = cv_screen._detect_screen(cv_session.settings, cv_session.store, image)
    assert result["screen"] == "ServantInventoryFull"

    image[265:380, 1000:1530] = 0
    result = cv_screen._detect_screen(cv_session.settings, cv_session.store, image)
    assert result["screen"] == "BattleResultContinue"


@pytest.mark.parametrize("size", ((2560, 1440), (1920, 1080), (1280, 720)))
def test_friend_limit_dialog_is_detected_over_the_friend_request_page(cv_session, size):
    _load_screen_assets(cv_session)

    fixture = SCREENSHOTS / "battle_result/cn_friend_limit.png"
    image = cv2.imread(str(fixture))
    assert image is not None
    # Only the three relevant regions of the real capture are retained; player data is omitted.
    image = cv2.resize(image, size, interpolation=cv2.INTER_AREA)

    assert (
        cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"]
        == "BattleResultFriendRequest"
    )
    limit = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        image,
        "BattleResultFriendRequest",
        "friend_limit_reached",
    )
    close = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        image,
        "BattleResultFriendRequest",
        "friend_limit_close",
    )
    assert limit["found"]
    assert close["found"]
    assert close["x"] == pytest.approx(0.5, abs=0.01)
    assert close["y"] == pytest.approx(0.78, abs=0.01)


@pytest.mark.parametrize(
    "filename",
    (
        "battle_result/friend_request.png",
        "battle_result/cn_exp_level_up.png",
        "battle_result/cn_bond_level_up_6.png",
    ),
)
def test_friend_limit_probe_does_not_match_other_result_pages(cv_session, filename):
    _load_screen_assets(cv_session)

    fixture = SCREENSHOTS / filename
    image = cv2.imread(str(fixture))
    assert image is not None
    assert not cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        image,
        "BattleResultFriendRequest",
        "friend_limit_reached",
    )["found"]


def test_friend_limit_message_and_close_button_are_independent_probes(cv_session):
    _load_screen_assets(cv_session)

    fixture = SCREENSHOTS / "battle_result/cn_friend_limit.png"
    image = cv2.imread(str(fixture))
    assert image is not None
    without_close = image.copy()
    without_close[777:908, 729:1191] = 0
    assert cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        without_close,
        "BattleResultFriendRequest",
        "friend_limit_reached",
    )["found"]
    assert not cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        without_close,
        "BattleResultFriendRequest",
        "friend_limit_close",
    )["found"]
    without_limit = image.copy()
    without_limit[464:551, 768:1152] = 0
    assert not cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        without_limit,
        "BattleResultFriendRequest",
        "friend_limit_reached",
    )["found"]
    assert cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        without_limit,
        "BattleResultFriendRequest",
        "friend_limit_close",
    )["found"]


def test_five_star_ce_drop_template_hits_expected_loot_cells(cv_session):
    cases = [
        (
            SCREENSHOTS / "battle_result/five_star_ce_drop_one_cell.jpg",
            [(0, 1)],
        ),
    ]
    template_path = DATA_DIR / "templates" / "stars_5.png"
    tmpl = cv2.imread(str(template_path), cv2.IMREAD_GRAYSCALE)
    assert tmpl is not None

    tmpl = cv2.resize(tmpl, (88, 20), interpolation=cv2.INTER_AREA)
    cell_w, cell_h = 177, 194
    x0, y0 = 232, 131
    x_gaps = [29, 29, 30, 29, 29, 29]
    row_gap = 19
    search = {"x": 0.435, "y": 0.737, "w": 0.548, "h": 0.160}
    cols = [x0]
    for gap in x_gaps:
        cols.append(cols[-1] + cell_w + gap)

    for screenshot_path, expected_hits in cases:
        img = cv2.imread(str(screenshot_path), cv2.IMREAD_COLOR)
        assert img is not None

        hits: list[tuple[int, int]] = []
        for row in range(2):
            cell_y = y0 + row * (cell_h + row_gap)
            for col, cell_x in enumerate(cols):
                region = {
                    "x": (cell_x + cell_w * search["x"]) / 1920,
                    "y": (cell_y + cell_h * search["y"]) / 1080,
                    "w": cell_w * search["w"] / 1920,
                    "h": cell_h * search["h"] / 1080,
                }
                match = cv_session.store.match_template_region(img, tmpl, region, 0.55)
                if match["found"]:
                    hits.append((row, col))

        assert hits == expected_hits


class TestDetectScreen:
    @pytest.mark.parametrize(
        "detect",
        [
            {"template": "missing"},
            {"template": "missing", "labelLuma": {"templateThreshold": 120, "minMean": 120}},
            {"templates": ["missing"]},
            {"templateOptions": [{"template": "missing"}]},
            {"requiredTemplates": [{"template": "missing"}]},
        ],
    )
    def test_runtime_detection_reports_missing_template(self, cv_session, detect):
        cv_session.settings.config = {"screens": {"Battle": {"detect": detect}}}
        with pytest.raises(TemplateLoadError) as caught:
            cv_screen._detect_screen(
                cv_session.settings, cv_session.store, _make_bgr_image(200, 200), ["Battle"]
            )
        assert caught.value.response["errorCode"] == "template_load_failed"
        assert caught.value.response["templateKey"] == "missing"

    def test_runtime_detection_ignores_other_workflows(self, cv_session):
        patch = _gradient_patch(20)
        cv_session.store.templates["battle"] = patch
        image = _make_bgr_image(200, 200)
        image[10:30, 10:30] = cv2.merge([patch, patch, patch])
        cv_session.settings.config = {
            "screens": {
                "Main": {"detect": {"template": "missing"}},
                "Battle": {"detect": {"template": "battle"}},
            }
        }
        result = cv_screen._detect_screen(cv_session.settings, cv_session.store, image, ["Battle"])
        assert result["screen"] == "Battle"
        assert "error" not in result

    def test_unknown_when_config_empty(self, cv_session):
        img = _make_bgr_image(200, 200)
        assert cv_screen._detect_screen(cv_session.settings, cv_session.store, img) == {
            "screen": "Unknown",
            "score": 0.0,
        }

    def test_missing_template_raises_loading_error(self, cv_session):
        cv_session.settings.config = {
            "screens": {
                "Foo": {
                    "detect": {
                        "template": "missing_template",
                        "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                        "threshold": 0.5,
                    }
                }
            }
        }
        img = _make_bgr_image(200, 200)
        with pytest.raises(TemplateLoadError, match="missing_template"):
            cv_screen._detect_screen(cv_session.settings, cv_session.store, img)

    def test_picks_matching_screen(self, cv_session):
        patch = _gradient_patch(20)
        patch_3ch = cv2.merge([patch, patch, patch])
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        img[10:30, 10:30] = patch_3ch

        cv_session.store.templates["tmpl_foo"] = patch.copy()
        cv_session.settings.config = {
            "screens": {
                "Foo": {
                    "detect": {
                        "template": "tmpl_foo",
                        "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                        "threshold": 0.8,
                    }
                }
            }
        }
        result = cv_screen._detect_screen(cv_session.settings, cv_session.store, img)
        assert result["screen"] == "Foo"
        assert result["score"] >= 0.8

    def test_best_score_wins(self, cv_session):
        """When multiple screens match, the one with the highest score wins."""
        patch = _gradient_patch(20)
        patch_3ch = cv2.merge([patch, patch, patch])
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        img[10:30, 10:30] = patch_3ch

        noisy_patch = patch.copy()
        noisy_patch[0, 0] = 250

        cv_session.store.templates["exact"] = patch.copy()
        cv_session.store.templates["noisy"] = noisy_patch
        cv_session.settings.config = {
            "screens": {
                "Noisy": {
                    "detect": {
                        "template": "noisy",
                        "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                        "threshold": 0.5,
                    }
                },
                "Exact": {
                    "detect": {
                        "template": "exact",
                        "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                        "threshold": 0.5,
                    }
                },
            }
        }
        result = cv_screen._detect_screen(cv_session.settings, cv_session.store, img)
        assert result["screen"] == "Exact"

    def test_priority_wins_over_higher_score(self, cv_session):
        """Higher-priority screens should win once their own threshold
        passes, even if a lower-priority template scores slightly higher.

        This covers FGO's attack-card page: the BATTLE label remains
        visible and can score higher than the card-page speed button, but
        the runner must dispatch the frame to ``Screen::Attack``.
        """
        exact = _gradient_patch(20)
        weaker = exact.copy()
        weaker[0, 0] = 250
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        img[10:30, 10:30] = cv2.merge([exact, exact, exact])

        cv_session.store.templates["battle"] = exact.copy()
        cv_session.store.templates["attack"] = weaker
        cv_session.settings.config = {
            "screens": {
                "Battle": {
                    "detect": {
                        "template": "battle",
                        "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                        "threshold": 0.5,
                    }
                },
                "Attack": {
                    "detect": {
                        "template": "attack",
                        "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                        "threshold": 0.5,
                        "priority": 10,
                    }
                },
            }
        }

        result = cv_screen._detect_screen(cv_session.settings, cv_session.store, img)
        assert result["screen"] == "Attack"

    def test_cn_speed_one_card_screen_detects_as_attack(self, cv_session):
        templates_dir = SERVERS / "cn/templates"
        cv_json = SERVERS / "cn/cv.json"
        screenshot = SCREENSHOTS / "battle/actions/cn_speed_1.png"

        cv_session.store.load_templates(str(templates_dir))
        cv_session.settings.load_config(str(cv_json))
        img = cv2.imread(str(screenshot))
        assert img is not None

        for frame in (
            img,
            cv2.resize(img, (2560, 1440), interpolation=cv2.INTER_CUBIC),
        ):
            result = cv_screen._detect_screen(
                cv_session.settings,
                cv_session.store,
                frame,
                [
                    "Battle",
                    "Attack",
                    "BattleResultBond",
                    "BattleResultBondLevelUp",
                    "BattleResultExp",
                    "BattleResultExpLevelUp",
                    "BattleResultMasterLevelUp",
                    "BattleResultLoot",
                    "BattleResultLootEvent",
                ],
            )
            assert result["screen"] == "Attack"
            assert result["score"] >= 0.30

    def test_battle_speed_templates_probe_level_two_before_level_one(self, cv_session):
        screenshots = SCREENSHOTS
        speed_one = cv2.imread(str(screenshots / "battle/actions/cn_speed_1.png"))
        speed_two = cv2.imread(str(screenshots / "battle/cards/jp_command.png"))
        assert speed_one is not None
        assert speed_two is not None

        cn_resources = SERVERS / "cn"
        cv_session.store.load_templates(str(cn_resources / "templates"))
        cv_session.settings.load_config(str(cn_resources / "cv.json"))
        assert not cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            speed_one,
            "Attack",
            "battle_speed_2",
        )["found"]
        assert cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            speed_one,
            "Attack",
            "battle_speed_1",
        )["found"]

        jp_resources = SERVERS / "jp"
        cv_session.store.load_templates(str(jp_resources / "templates"))
        cv_session.settings.load_config(str(jp_resources / "cv.json"))
        assert cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            speed_two,
            "Attack",
            "battle_speed_2",
        )["found"]
        assert (
            cv_screen._detect_screen(cv_session.settings, cv_session.store, speed_two)["screen"] == "Attack"
        )

    @pytest.mark.parametrize(
        ("server", "screenshot_name", "level", "optimal_scale"),
        [
            ("cn", "battle/actions/cn_speed_1.png", 1, 1.82),
            ("jp", "battle/cards/jp_command.png", 2, 1.86),
        ],
    )
    def test_battle_speed_template_scale_is_best_across_resolutions(
        self, cv_session, server, screenshot_name, level, optimal_scale
    ):

        resources = SERVERS / server
        cv_session.store.load_templates(str(resources / "templates"))
        key = f"battle/button_battle_speed_{level}"
        template = cv_session.store.templates[key]
        region = (
            {"x": 0.873, "y": 0.056, "w": 0.026, "h": 0.060}
            if level == 1
            else {"x": 0.862, "y": 0.056, "w": 0.050, "h": 0.060}
        )
        screenshot = SCREENSHOTS / screenshot_name
        original = cv2.imread(str(screenshot))
        assert original is not None
        alternate_size = (2560, 1440) if original.shape[1] == 1920 else (1920, 1080)
        interpolation = cv2.INTER_CUBIC if alternate_size[0] > original.shape[1] else cv2.INTER_AREA
        alternate = cv2.resize(original, alternate_size, interpolation=interpolation)

        candidate_scales = [1.0, 1.5, 1.7, 1.8, optimal_scale, 1.9, 2.0]
        minimum_scores = {}
        for scale in candidate_scales:
            minimum_scores[scale] = min(
                cv_session.store.score_template_region(
                    frame,
                    template,
                    region,
                    0.0,
                    key,
                    template_scale=scale,
                )["score"]
                for frame in (original, alternate)
            )

        assert max(minimum_scores, key=minimum_scores.get) == optimal_scale
        assert minimum_scores[optimal_scale] >= 0.97

    def test_templates_list_takes_best_variant(self, cv_session):
        """A screen carrying multiple variant templates should match when
        *any* variant is present in the frame, and the reported score
        should be the best-matching variant's score.

        Mirrors the production layout where ``BattleResultFriendRequest``
        on CN ships both a light-background and a dark-background skin
        of the friend-request prompt under the same screen name."""
        patch = _gradient_patch(20)
        patch_3ch = cv2.merge([patch, patch, patch])
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        img[10:30, 10:30] = patch_3ch

        # ``light`` doesn't appear in ``img``; ``dark`` does. The detector
        # should still flag the screen because ``dark`` is a variant of
        # the same screen.
        light_only = _gradient_patch(20)
        light_only[:] = 0  # solid black, won't correlate with the patch
        cv_session.store.templates["light"] = light_only
        cv_session.store.templates["dark"] = patch.copy()
        cv_session.settings.config = {
            "screens": {
                "FriendRequest": {
                    "detect": {
                        "templates": ["light", "dark"],
                        "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                        "threshold": 0.8,
                    }
                }
            }
        }
        result = cv_screen._detect_screen(cv_session.settings, cv_session.store, img)
        assert result["screen"] == "FriendRequest"
        assert result["score"] >= 0.8

    def test_templates_list_skips_when_no_variant_matches(self, cv_session):
        """If none of the listed variants are in the frame, the screen
        must stay Unknown — variants are alternatives, not 'either-or-also'."""
        # The frame contains a horizontal gradient; the variant templates
        # are inverted / vertical gradients, both with non-trivial
        # variance but anti-correlated with the patch in the frame.
        horizontal = _gradient_patch(20)
        vertical = horizontal.T.copy()
        inverted = (255 - horizontal).copy()
        cv_session.store.templates["light"] = vertical
        cv_session.store.templates["dark"] = inverted

        patch_3ch = cv2.merge([horizontal, horizontal, horizontal])
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        img[10:30, 10:30] = patch_3ch

        cv_session.settings.config = {
            "screens": {
                "FriendRequest": {
                    "detect": {
                        "templates": ["light", "dark"],
                        "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                        "threshold": 0.95,
                    }
                }
            }
        }
        result = cv_screen._detect_screen(cv_session.settings, cv_session.store, img)
        assert result["screen"] == "Unknown"

    def test_required_templates_all_must_match(self, cv_session):
        """requiredTemplates are an AND condition for a single screen."""
        first = _gradient_patch(20)
        second = _gradient_patch(12)
        second = (255 - second).copy()
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        img[10:30, 10:30] = cv2.merge([first, first, first])
        img[80:92, 120:132] = cv2.merge([second, second, second])

        cv_session.store.templates["left_anchor"] = first.copy()
        cv_session.store.templates["refresh_button"] = second.copy()
        cv_session.settings.config = {
            "screens": {
                "SupportSelect": {
                    "detect": {
                        "requiredTemplates": [
                            {
                                "template": "left_anchor",
                                "region": {"x": 0.0, "y": 0.0, "w": 0.5, "h": 0.5},
                                "threshold": 0.8,
                            },
                            {
                                "template": "refresh_button",
                                "region": {"x": 0.5, "y": 0.3, "w": 0.4, "h": 0.4},
                                "threshold": 0.8,
                            },
                        ]
                    }
                }
            }
        }

        result = cv_screen._detect_screen(cv_session.settings, cv_session.store, img)
        assert result["screen"] == "SupportSelect"
        assert result["score"] >= 0.8

    def test_required_templates_skip_when_any_probe_misses(self, cv_session):
        """A partial requiredTemplates match must not identify the screen."""
        patch = _gradient_patch(20)
        missing = (255 - patch).copy()
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        img[10:30, 10:30] = cv2.merge([patch, patch, patch])

        cv_session.store.templates["left_anchor"] = patch.copy()
        cv_session.store.templates["refresh_button"] = missing
        cv_session.settings.config = {
            "screens": {
                "SupportSelect": {
                    "detect": {
                        "requiredTemplates": [
                            {
                                "template": "left_anchor",
                                "region": {"x": 0.0, "y": 0.0, "w": 0.5, "h": 0.5},
                                "threshold": 0.8,
                            },
                            {
                                "template": "refresh_button",
                                "region": {"x": 0.5, "y": 0.5, "w": 0.5, "h": 0.5},
                                "threshold": 0.8,
                            },
                        ]
                    }
                }
            }
        }

        result = cv_screen._detect_screen(cv_session.settings, cv_session.store, img)
        assert result["screen"] == "Unknown"

    def test_templates_list_falls_back_to_legacy_template_key(self, cv_session):
        """``template`` (singular) keeps working when ``templates`` is
        absent — the new schema is purely additive."""
        patch = _gradient_patch(20)
        patch_3ch = cv2.merge([patch, patch, patch])
        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        img[10:30, 10:30] = patch_3ch

        cv_session.store.templates["legacy"] = patch.copy()
        cv_session.settings.config = {
            "screens": {
                "Legacy": {
                    "detect": {
                        "template": "legacy",
                        "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                        "threshold": 0.8,
                    }
                }
            }
        }
        result = cv_screen._detect_screen(cv_session.settings, cv_session.store, img)
        assert result["screen"] == "Legacy"
        assert result["score"] >= 0.8

    def test_load_templates_can_append_with_key_prefix(self, cv_session, tmp_path):
        shared_dir = tmp_path / "shared"
        server_dir = tmp_path / "server"
        shared_dir.mkdir()
        server_dir.mkdir()

        shared_patch = _gradient_patch(20)
        server_patch = (255 - shared_patch).copy()
        _save_image(shared_patch, str(shared_dir / "screen_support_select.png"))
        _save_image(server_patch, str(server_dir / "screen_support_select.png"))

        result = cv_session.store.load_templates(str(shared_dir), key_prefix="shared")
        assert result["ok"] is True
        assert "shared/screen_support_select" in cv_session.store.templates

        result = cv_session.store.load_templates(str(server_dir), append=True)
        assert result["ok"] is True
        assert "screen_support_select" in cv_session.store.templates
        assert "shared/screen_support_select" in cv_session.store.templates
        assert not np.array_equal(
            cv_session.store.templates["screen_support_select"],
            cv_session.store.templates["shared/screen_support_select"],
        )

    def test_load_config_can_merge_shared_and_server_screens(self, cv_session, tmp_path):
        shared_path = tmp_path / "shared.json"
        server_path = tmp_path / "server.json"
        shared_path.write_text(
            json.dumps(
                {
                    "screens": {
                        "SupportSelect": {
                            "detect": {
                                "requiredTemplates": [
                                    {
                                        "template": "shared/screen_support_select",
                                        "region": {"x": 0, "y": 0, "w": 0.045, "h": 0.233},
                                        "threshold": 0.75,
                                    }
                                ]
                            }
                        }
                    }
                }
            ),
            encoding="utf-8",
        )
        server_path.write_text(
            json.dumps(
                {
                    "screens": {
                        "SupportSelect": {
                            "variants": {
                                "main": {
                                    "elements": {"support_scroll_end": {"template": "support_scroll_end"}}
                                }
                            }
                        }
                    }
                }
            ),
            encoding="utf-8",
        )

        assert cv_session.settings.load_config(str(shared_path))["ok"] is True
        assert cv_session.settings.load_config(str(server_path), merge=True)["ok"] is True

        support = cv_session.settings.config["screens"]["SupportSelect"]
        assert "requiredTemplates" in support["detect"]
        assert "variants" in support

    def test_cn_friend_request_dark_template_is_bundled(self):
        """The dark-skin friend-request template must ship in the CN
        templates dir and be referenced in cn/cv.json — otherwise the
        dark prompt slips through and the runner stops tapping skip."""
        cn_templates = os.path.join(SERVERS, "cn", "templates")
        cn_cv_json = os.path.join(SERVERS, "cn", "cv.json")
        if not (os.path.isdir(cn_templates) and os.path.isfile(cn_cv_json)):
            pytest.skip("CN server resources not available in this checkout")

        light_path = os.path.join(cn_templates, "battle-result/text_battle_result_friend_request.png")
        dark_path = os.path.join(cn_templates, "battle-result/text_battle_result_friend_request_dark.png")
        assert os.path.isfile(light_path), light_path
        assert os.path.isfile(dark_path), dark_path

        with open(cn_cv_json, "r", encoding="utf-8") as f:
            cfg = json.load(f)
        detect = cfg["screens"]["BattleResultFriendRequest"]["detect"]
        keys = detect.get("templates") or [detect.get("template")]
        assert "battle-result/text_battle_result_friend_request" in keys
        assert "battle-result/text_battle_result_friend_request_dark" in keys

    @pytest.mark.parametrize("server", ["cn", "jp"])
    def test_battle_result_bond_level_up_template_is_bundled(self, server):
        """Bond level-up overlays hide the normal bond label, so each
        server must ship a separate screen with its own search region."""
        templates_dir = os.path.join(SERVERS, server, "templates")
        cv_json = os.path.join(SERVERS, server, "cv.json")
        if not (os.path.isdir(templates_dir) and os.path.isfile(cv_json)):
            pytest.skip(f"{server} server resources not available in this checkout")

        normal_path = os.path.join(templates_dir, "battle-result/text_battle_result_bond.png")
        level_up_path = os.path.join(templates_dir, "battle-result/text_battle_result_bond_level_up.png")
        assert os.path.isfile(normal_path), normal_path
        assert os.path.isfile(level_up_path), level_up_path

        with open(cv_json, "r", encoding="utf-8") as f:
            cfg = json.load(f)
        bond_detect = cfg["screens"]["BattleResultBond"]["detect"]
        bond_keys = bond_detect.get("templates") or [bond_detect.get("template")]
        assert "battle-result/text_battle_result_bond" in bond_keys

        level_up_detect = cfg["screens"]["BattleResultBondLevelUp"]["detect"]
        level_up_keys = level_up_detect.get("templates") or [level_up_detect.get("template")]
        assert "battle-result/text_battle_result_bond_level_up" in level_up_keys
        assert level_up_detect["priority"] > 0

    @pytest.mark.parametrize(
        ("server", "expected_keyword", "expected_name_field", "expected_anchor_threshold"),
        [
            ("cn", "从者币", "nameCN", 0.82),
            ("jp", "サーヴァントコイン", "nameJP", 0.9),
        ],
    )
    def test_battle_result_bond_level_up_read_config_is_bundled(
        self, server, expected_keyword, expected_name_field, expected_anchor_threshold
    ):
        templates_dir = os.path.join(SERVERS, server, "templates")
        cv_json = os.path.join(SERVERS, server, "cv.json")
        if not (os.path.isdir(templates_dir) and os.path.isfile(cv_json)):
            pytest.skip(f"{server} server resources not available in this checkout")

        anchor_path = os.path.join(templates_dir, "battle-result/text_battle_result_bond_level_up_anchor.png")
        assert os.path.isfile(anchor_path), anchor_path

        with open(cv_json, "r", encoding="utf-8") as f:
            cfg = json.load(f)
        read = cfg["screens"]["BattleResultBondLevelUp"]["read"]
        assert read["anchor"]["template"] == "battle-result/text_battle_result_bond_level_up_anchor"
        assert read["anchor"]["threshold"] == expected_anchor_threshold
        assert read["servantOcrRegion"] == {
            "x": 0.497,
            "y": 0.526,
            "w": 0.481,
            "h": 0.342,
        }
        assert read["afterLevelRegion"] == {
            "x": 0.84,
            "yOffsetFromAnchor": -0.065,
            "w": 0.073,
            "h": 0.13,
        }
        assert expected_keyword in read["servantCoinKeywords"]
        assert read["servantNameField"] == expected_name_field

    @pytest.mark.parametrize("expected_level", [1, 10, 11])
    @pytest.mark.parametrize("width", [1920, 2560])
    def test_bond_level_reader_distinguishes_repeated_digits_in_real_captures(
        self, cv_session, monkeypatch, expected_level, width
    ):
        resources = SERVERS / "cn"
        cv_session.store.load_templates(str(resources / "templates"))
        cv_session.settings.load_config(str(resources / "cv.json"))
        screenshot = SCREENSHOTS / f"battle_result/cn_bond_level_up_{expected_level}.jpg"
        image = cv2.imread(str(screenshot))
        assert image is not None
        if image.shape[1] != width:
            image = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_CUBIC)
        monkeypatch.setattr(
            cv_bond, "_ocr_region", lambda _ocr_service, _img, _region: {"fragments": [], "fullText": ""}
        )

        detected = cv_screen._detect_screen(
            cv_session.settings,
            cv_session.store,
            image,
            ["Battle", "BattleResultBond", "BattleResultBondLevelUp"],
        )
        result = cv_bond._read_bond_level_up(
            cv_session.catalogs,
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            image,
            debug=True,
        )

        assert detected["screen"] == "BattleResultBondLevelUp"
        assert result["ok"] is True, result.get("diagnostics")
        assert result["bondLevelAfter"] == expected_level, result.get("diagnostics")
        assert result["confidence"]["bondLevelAfter"] >= 0.85

    def test_bond_level_reader_reports_every_servant_sharing_the_name(self, cv_session):
        resources = SERVERS / "cn"
        cv_session.store.load_templates(str(resources / "templates"))
        cv_session.settings.load_config(str(resources / "cv.json"))
        cv_session.catalogs.servant_catalog_cache = [
            {"id": 302700, "collectionNo": 146, "className": "lancer", "nameCN": "美杜莎"},
            {"id": 100, "collectionNo": 2, "className": "saber", "nameCN": "阿尔托莉雅·潘德拉贡"},
            {"id": 200, "collectionNo": 384, "className": "saber", "nameCN": "美杜莎"},
        ]
        image = cv2.imread(str(SCREENSHOTS / "battle_result/cn_bond_level_up_10_medusa_saber.jpg"))
        assert image is not None

        result = cv_bond._read_bond_level_up(
            cv_session.catalogs, cv_session.ocr_service, cv_session.settings, cv_session.store, image
        )

        assert result["bondLevelAfter"] == 10
        assert result["servantCollectionNos"] == [146, 384]

    @pytest.mark.parametrize("server", ["cn", "jp"])
    @pytest.mark.parametrize("level", [1, 9, 10, 11, 12, 13, 14, 15])
    @pytest.mark.parametrize("width", [1920, 2560])
    def test_bond_level_digits_preserve_one_and_two_digit_levels(self, cv_session, server, level, width):
        resources = SERVERS / server
        cv_session.store.load_templates(str(resources / "templates"))
        image = _make_bgr_image(1920, 1080)
        region = {"x": 0.84, "y": 0.40, "w": 0.073, "h": 0.13}
        x = round(region["x"] * 1920) + 5
        y = round(region["y"] * 1080) + 10
        for digit in str(level):
            template = cv_session.store.get_template(f"digit/digit_{digit}")
            glyph = cv2.resize(template, None, fx=2.0, fy=2.0, interpolation=cv2.INTER_CUBIC)
            h, w = glyph.shape[:2]
            image[y : y + h, x : x + w] = cv2.cvtColor(glyph, cv2.COLOR_GRAY2BGR)
            x += w + 8
        if width != 1920:
            image = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_CUBIC)

        result = cv_bond._read_bond_level_after(cv_session.store, image, region, debug=True)

        assert result["found"] is True, result.get("diagnostics")
        assert result["value"] == level, result.get("diagnostics")

    @pytest.mark.parametrize(
        ("server", "screenshot_rel", "expected_level", "expected_name"),
        [
            (
                "cn",
                ("battle_result", "cn_bond_level_up_2_jalter_santa_lily.png"),
                2,
                "贞德·Alter·Santa·Lily",
            ),
            (
                "cn",
                ("battle_result", "cn_bond_level_up_6.png"),
                6,
                "歌果",
            ),
            (
                "cn",
                ("battle_result", "cn_bond_level_up_multi_level.png"),
                5,
                "赫费斯提翁",
            ),
            (
                "jp",
                ("battle_result", "jp_bond_level_up_2_spartacus.png"),
                2,
                "スパルタクス",
            ),
        ],
    )
    def test_battle_result_bond_level_up_reader_real_captures(
        self, cv_session, server, screenshot_rel, expected_level, expected_name
    ):
        templates_dir = os.path.join(SERVERS, server, "templates")
        cv_json = os.path.join(SERVERS, server, "cv.json")
        screenshot = os.path.join(SCREENSHOTS, *screenshot_rel)
        if not (os.path.isdir(templates_dir) and os.path.isfile(cv_json) and os.path.isfile(screenshot)):
            pytest.skip(f"{server} resources or bond-level screenshot not available")

        cv_session.store.load_templates(templates_dir)
        cv_session.settings.load_config(cv_json)

        cv_session.ocr_service.set_server(server.upper())
        img = cv2.imread(screenshot)
        assert img is not None

        result = cv_bond._read_bond_level_up(
            cv_session.catalogs,
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            img,
            debug=True,
        )
        assert result["ok"] is True, result.get("diagnostics")
        assert result["bondLevelAfter"] == expected_level
        assert result["servantNameMatched"] == expected_name
        assert result["confidence"]["anchor"] >= 0.9
        assert result["confidence"]["bondLevelAfter"] >= 0.85
        assert result["servantMatchScore"] >= 0.72

    def test_cn_bond_level_reader_tolerates_soft_1080p_anchor(self, cv_session, monkeypatch):
        """Small CN anchor text varies enough at 1080p to fall below 0.9.

        Keep accepting a softened level-up overlay while proving that an
        ordinary bond result still cannot clear the relaxed anchor threshold.
        """
        templates_dir = os.path.join(SERVERS, "cn", "templates")
        cv_json = os.path.join(SERVERS, "cn", "cv.json")
        screenshots_dir = SCREENSHOTS
        level_up_path = os.path.join(screenshots_dir, "battle_result/cn_bond_level_up.jpg")
        normal_bond_path = os.path.join(screenshots_dir, "battle_result/bond.png")
        if not all(
            os.path.exists(path) for path in (templates_dir, cv_json, level_up_path, normal_bond_path)
        ):
            pytest.skip("CN production resources or bond-result fixtures not available")

        cv_session.store.load_templates(templates_dir)
        cv_session.settings.load_config(cv_json)

        monkeypatch.setattr(
            cv_bond,
            "_ocr_region",
            lambda _ocr_service, _img, _region: {"fragments": [], "fullText": ""},
        )
        level_up = cv2.imread(level_up_path)
        assert level_up is not None
        softened = cv2.GaussianBlur(level_up, (7, 7), 0)

        result = cv_bond._read_bond_level_up(
            cv_session.catalogs,
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            softened,
            debug=True,
        )

        anchor_threshold = cv_session.settings.config["screens"]["BattleResultBondLevelUp"]["read"]["anchor"][
            "threshold"
        ]
        assert result["ok"] is True, result.get("diagnostics")
        assert result["bondLevelAfter"] == 6
        assert anchor_threshold <= result["confidence"]["anchor"] < 0.9
        assert result["confidence"]["bondLevelAfter"] >= 0.85

        normal_bond = cv2.imread(normal_bond_path)
        assert normal_bond is not None
        normal_result = cv_bond._read_bond_level_up(
            cv_session.catalogs,
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            normal_bond,
            debug=True,
        )
        assert normal_result["ok"] is False
        assert normal_result["reason"] == "anchor_not_found"

    def test_bond_level_reader_keeps_level_when_servant_ocr_is_not_ready(self, cv_session, monkeypatch):
        """Delayed coin-row reveal must not discard a correctly read level."""
        templates_dir = os.path.join(SERVERS, "cn", "templates")
        cv_json = os.path.join(SERVERS, "cn", "cv.json")
        screenshot = os.path.join(SCREENSHOTS, "battle_result/cn_bond_level_up_6.png")
        if not (os.path.isdir(templates_dir) and os.path.isfile(cv_json) and os.path.isfile(screenshot)):
            pytest.skip("CN production resources or fixture not available")

        cv_session.store.load_templates(templates_dir)
        cv_session.settings.load_config(cv_json)
        img = cv2.imread(screenshot)
        assert img is not None
        monkeypatch.setattr(
            cv_bond,
            "_ocr_region",
            lambda _ocr_service, _img, _region: {"fragments": [], "fullText": ""},
        )

        result = cv_bond._read_bond_level_up(
            cv_session.catalogs,
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            img,
            debug=True,
        )

        assert result["ok"] is True, result.get("diagnostics")
        assert result["bondLevelAfter"] == 6
        assert result.get("servantNameMatched") is None
        assert result["diagnostics"]["servantReadReason"] == "servant_coin_row_not_found"

    @pytest.mark.parametrize(
        "screenshot_name",
        [
            "battle_result/cn_bond_level_up.jpg",
            "battle_result/cn_bond_level_up_multi_level.png",
        ],
    )
    def test_cn_battle_result_bond_level_up_detects_real_capture(self, cv_session, screenshot_name):
        """Both compact and multi-level overlays must beat the battle HUD."""
        templates_dir = os.path.join(SERVERS, "cn", "templates")
        cv_json = os.path.join(SERVERS, "cn", "cv.json")
        screenshot = os.path.join(SCREENSHOTS, screenshot_name)
        if not (os.path.isdir(templates_dir) and os.path.isfile(cv_json) and os.path.isfile(screenshot)):
            pytest.skip("CN production resources or fixture not available")

        cv_session.store.load_templates(templates_dir)
        cv_session.settings.load_config(cv_json)
        img = cv2.imread(screenshot)
        assert img is not None

        result = cv_screen._detect_screen(
            cv_session.settings,
            cv_session.store,
            img,
            [
                "Battle",
                "Attack",
                "BattleResultBond",
                "BattleResultBondLevelUp",
                "BattleResultExp",
                "BattleResultExpLevelUp",
                "BattleResultMasterLevelUp",
                "BattleResultLoot",
                "BattleResultLootEvent",
            ],
        )
        assert result["screen"] == "BattleResultBondLevelUp"
        assert result["score"] >= 0.85

    @pytest.mark.parametrize("name", ["cn_bond_ce", "cn_bond_ce_sparkle"])
    @pytest.mark.parametrize("size", [(1920, 1080), (1280, 720), (1600, 900), (2560, 1440)])
    def test_cn_bond_ce_page_detects_real_capture(self, cv_session, name, size):
        """Reaching bond level 10 opens a page only its close button leaves."""
        cv_session.store.load_templates(str(SERVERS / "cn/templates"))
        cv_session.settings.load_config(str(SERVERS / "cn/cv.json"))
        img = cv2.imread(str(SCREENSHOTS / f"battle_result/{name}.jpg"))
        frame = cv2.resize(img, size, interpolation=cv2.INTER_AREA)
        result = cv_screen._detect_screen(cv_session.settings, cv_session.store, frame)
        assert result["screen"] == "BattleResultBondCe"

    def test_cn_bond_ce_page_needs_both_the_close_button_and_the_subtitle(self, cv_session):
        """Servant details share the close button but show the class instead."""
        cv_session.store.load_templates(str(SERVERS / "cn/templates"))
        cv_session.settings.load_config(str(SERVERS / "cn/cv.json"))
        page = cv2.imread(str(SCREENSHOTS / "battle_result/cn_bond_ce.jpg"))
        servant = page.copy()
        title = cv2.imread(str(SCREENSHOTS / "bond_limit/cn_detail_at_cap.jpg"))
        servant[:144, 1052:1904] = title[:144, 1052:1904]
        no_close = page.copy()
        no_close[:120, :120] = 0
        for frame in (servant, no_close):
            result = cv_screen._detect_screen(
                cv_session.settings, cv_session.store, frame, ["BattleResultBondCe"]
            )
            assert result["screen"] == "Unknown"

    def test_cn_bond_ce_page_is_not_reported_for_other_captures(self, cv_session):
        cv_session.store.load_templates(str(SERVERS / "cn/templates"))
        cv_session.settings.load_config(str(SERVERS / "cn/cv.json"))
        captures = [
            path
            for path in SCREENSHOTS.rglob("*")
            if path.suffix in (".jpg", ".png") and not path.stem.startswith("cn_bond_ce")
        ]
        assert captures
        for path in captures:
            result = cv_screen._detect_screen(
                cv_session.settings, cv_session.store, cv2.imread(str(path)), ["BattleResultBondCe"]
            )
            assert result["screen"] == "Unknown", path

    def test_jp_battle_result_bond_level_up_detects_real_capture(self, cv_session):
        """JP bond level-up text sits higher than CN, while the battle HUD
        remains visible; the dedicated result screen must still win."""
        templates_dir = os.path.join(SERVERS, "jp", "templates")
        cv_json = os.path.join(SERVERS, "jp", "cv.json")
        screenshot = os.path.join(SCREENSHOTS, "battle_result/jp_bond_level_up_2_spartacus.png")
        if not (os.path.isdir(templates_dir) and os.path.isfile(cv_json) and os.path.isfile(screenshot)):
            pytest.skip("JP production resources or fixture not available")

        cv_session.store.load_templates(templates_dir)
        cv_session.settings.load_config(cv_json)
        img = cv2.imread(screenshot)
        assert img is not None

        result = cv_screen._detect_screen(cv_session.settings, cv_session.store, img)
        assert result["screen"] == "BattleResultBondLevelUp"
        assert result["score"] >= 0.85

    def test_cn_battle_result_exp_level_up_detects_real_capture(self, cv_session):
        """The EXP level-up overlay leaves the battle HUD visible, so the
        dedicated result screen must beat the base Battle screen."""
        templates_dir = os.path.join(SERVERS, "cn", "templates")
        cv_json = os.path.join(SERVERS, "cn", "cv.json")
        screenshot = os.path.join(SCREENSHOTS, "battle_result/cn_exp_level_up.png")
        if not (os.path.isdir(templates_dir) and os.path.isfile(cv_json) and os.path.isfile(screenshot)):
            pytest.skip("CN production resources or fixture not available")

        cv_session.store.load_templates(templates_dir)
        cv_session.settings.load_config(cv_json)
        img = cv2.imread(screenshot)
        assert img is not None

        result = cv_screen._detect_screen(
            cv_session.settings,
            cv_session.store,
            img,
            [
                "Battle",
                "Attack",
                "BattleResultBond",
                "BattleResultBondLevelUp",
                "BattleResultExp",
                "BattleResultExpLevelUp",
                "BattleResultMasterLevelUp",
                "BattleResultLoot",
                "BattleResultLootEvent",
            ],
        )
        assert result["screen"] == "BattleResultExpLevelUp"
        assert result["score"] >= 0.85

    def test_jp_battle_result_master_level_up_detects_real_capture(self, cv_session):
        """The JP master-level template comes from a 1920-wide capture and
        must detect at both its native size and a 2560-wide stream."""
        templates_dir = os.path.join(SERVERS, "jp", "templates")
        cv_json = os.path.join(SERVERS, "jp", "cv.json")
        screenshot = os.path.join(SCREENSHOTS, "battle_result/jp_master_level_up.png")
        if not (os.path.isdir(templates_dir) and os.path.isfile(cv_json) and os.path.isfile(screenshot)):
            pytest.skip("JP production resources or fixture not available")

        cv_session.store.load_templates(templates_dir)
        cv_session.settings.load_config(cv_json)
        img = cv2.imread(screenshot)
        assert img is not None

        for frame in (
            img,
            cv2.resize(img, (2560, 1440), interpolation=cv2.INTER_CUBIC),
        ):
            result = cv_screen._detect_screen(cv_session.settings, cv_session.store, frame)
            assert result["screen"] == "BattleResultMasterLevelUp"
            assert result["score"] >= 0.85

    def test_cn_battle_result_loot_event_detects_real_capture(self, cv_session):
        """CN events can insert a rewards page after the normal loot page.

        It uses a different label position, so it has its own CV screen and
        Rust maps that screen back to the normal BattleResultLoot handler.
        """
        templates_dir = os.path.join(SERVERS, "cn", "templates")
        cv_json = os.path.join(SERVERS, "cn", "cv.json")
        screenshot = os.path.join(SCREENSHOTS, "battle_result/cn_loot_event.png")
        if not (os.path.isdir(templates_dir) and os.path.isfile(cv_json) and os.path.isfile(screenshot)):
            pytest.skip("CN production resources or loot-event fixture not available")

        cv_session.store.load_templates(templates_dir)
        cv_session.settings.load_config(cv_json)
        img = cv2.imread(screenshot)
        assert img is not None

        for frame in (
            img,
            cv2.resize(img, (1920, 1080), interpolation=cv2.INTER_AREA),
        ):
            result = cv_screen._detect_screen(
                cv_session.settings,
                cv_session.store,
                frame,
                [
                    "Battle",
                    "Attack",
                    "BattleResultBond",
                    "BattleResultBondLevelUp",
                    "BattleResultExp",
                    "BattleResultExpLevelUp",
                    "BattleResultMasterLevelUp",
                    "BattleResultLoot",
                    "BattleResultLootEvent",
                ],
            )
            assert result["screen"] == "BattleResultLootEvent"
            assert result["score"] >= 0.85

    def test_jp_battle_result_loot_event_detects_real_capture(self, cv_session):
        """JP event rewards use a localized label and search region."""
        templates_dir = SERVERS / "jp" / "templates"
        cv_json = SERVERS / "jp" / "cv.json"
        template = templates_dir / "battle-result/text_battle_result_loot_event.png"
        screenshot = (
            SCREENSHOTS / "battle_result/jp_loot_event.png"
        )

        assert template.is_file(), template
        with cv_json.open(encoding="utf-8") as f:
            detect = json.load(f)["screens"]["BattleResultLootEvent"]["detect"]
        assert detect == {
            "template": "battle-result/text_battle_result_loot_event",
            "region": {"x": 0.12, "y": 0.681, "w": 0.282, "h": 0.091},
            "threshold": 0.85,
        }

        assert screenshot.is_file(), screenshot

        cv_session.store.load_templates(str(templates_dir))
        cv_session.settings.load_config(str(cv_json))
        img = cv2.imread(str(screenshot))
        assert img is not None

        for frame in (
            img,
            cv2.resize(img, (1920, 1080), interpolation=cv2.INTER_AREA),
        ):
            result = cv_screen._detect_screen(cv_session.settings, cv_session.store, frame)
            assert result["screen"] == "BattleResultLootEvent"
            assert result["score"] >= 0.85
