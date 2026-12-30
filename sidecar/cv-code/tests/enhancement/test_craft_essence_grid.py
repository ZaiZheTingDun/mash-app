import os

import cv2
import mash_cv.core.sampling as cv_sampling
import mash_cv.detection.elements as cv_elements
import mash_cv.enhancement.craft_essence as cv_craft_essence
import mash_cv.enhancement.grid as cv_grid
import numpy as np
import pytest

from ..paths import REPO_ROOT, SCREENSHOTS


def _load_craft_essence_enhancement_assets(cv_session):
    shared = os.path.join(REPO_ROOT, "src-tauri", "resources", "servers", "shared")
    cn = os.path.join(REPO_ROOT, "src-tauri", "resources", "servers", "cn")
    assert cv_session.store.load_templates(os.path.join(shared, "templates"), key_prefix="shared")["ok"]
    assert cv_session.store.load_templates(os.path.join(cn, "templates"), append=True)["ok"]
    assert cv_session.settings.load_config(os.path.join(shared, "cv.json"))["ok"]
    assert cv_session.settings.load_config(os.path.join(cn, "cv.json"), merge=True)["ok"]


def _ce_enhancement_fixture(name):
    return cv2.imread(str(SCREENSHOTS / "enhancement/craft_essence" / name))


def test_confirmation_background_filter_is_configured_per_element(cv_session):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("cn_confirm_dark_background.png")
    screen = cv_session.settings.config["screens"]["CraftEssenceEnhancement"]
    elements = screen["variants"]["main"]["elements"]
    spec = elements["dialog_enhancement_ce_confirm"]
    assert spec["backgroundLuma"] == 155
    assert elements["dialog_enhancement_ce_confirm_compact"]["backgroundLuma"] == 155

    def match(options):
        return cv_elements._match_template_spec(cv_session.store, img, options, 0.8)

    plain = spec.copy()
    plain.pop("backgroundLuma")
    assert match(spec)["found"]
    assert not match(plain)["found"]
    # Removing every stroke would yield a constant template and a spurious perfect match.
    assert not match({**spec, "backgroundLuma": 255})["found"]


def test_craft_essence_target_list_with_existing_target_is_not_material_list(cv_session):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("select_ce_with_existing_target.png")

    assert cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "CraftEssenceEnhancement",
        "button_enhancement_ce_select_ce_mark",
    )["found"]
    assert not cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "CraftEssenceEnhancement",
        "button_enhancement_ce_clean_all_select",
    )["found"]
    assert not cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "CraftEssenceEnhancement",
        "button_enhancement_ce_clean_all_select_ready",
    )["found"]


@pytest.mark.parametrize(
    ("fixture", "element"),
    (
        ("main.png", "icon_enhancement_result"),
        ("main.png", "element_enhancement_ce_stripe"),
        ("main_yellow_target.png", "icon_enhancement_result"),
        ("main_yellow_target.png", "element_enhancement_ce_stripe"),
        ("main.png", "element_enhancement_new"),
        ("ready.png", "element_enhancement_ce_stripe"),
        ("ready.png", "button_enhancement_ready"),
        (
            "recommend_executed_ready.png",
            "element_enhancement_ce_stripe",
        ),
        (
            "recommend_executed_ready.png",
            "button_enhancement_ready",
        ),
        ("select_ce.png", "button_enhancement_ce_select_ce_mark"),
        ("select_ce.png", "button_scale_level_3"),
        ("select_ce.png", "button_enhancement_ce_select_ce_desc"),
        (
            "select_ce_filter.png",
            "scroll_bar_enhancement_filter",
        ),
        (
            "inventory_bottom_sparse.png",
            "element_enhancement_ce_scroll_end",
        ),
        ("select_exp.png", "button_enhancement_ce_clean_all_select"),
        ("select_exp.png", "button_scale_level_3"),
        ("material_same_target_markers.png", "button_scale_level_3"),
        ("select_ce_filter.png", "dialog_enhancement_ce_filter"),
        ("select_ce_filter.png", "button_enhancement_ce_filter_init"),
        ("select_ce_order.png", "dialog_enhancement_ce_order"),
        (
            "select_ce_order.png",
            "toggle_enhancement_ce_intelligent_order_off",
        ),
        (
            "select_ce_on.png",
            "toggle_enhancement_ce_intelligent_order_on",
        ),
        (
            "recommend_dialog_auto_off.png",
            "dialog_enhancement_ce_recommend_material",
        ),
        (
            "recommend_dialog_auto_on.png",
            "dialog_enhancement_ce_recommend_material",
        ),
        (
            "recommend_empty.png",
            "dialog_enhancement_ce_recommend_empty",
        ),
        (
            "enhanced_material_warning.png",
            "dialog_enhancement_ce_enhanced_material_warning",
        ),
        ("confirm.png", "dialog_enhancement_ce_confirm"),
        ("cn_confirm_dark_background.png", "dialog_enhancement_ce_confirm"),
        (
            "confirm_live_inventory_batch.png",
            "dialog_enhancement_ce_confirm_compact",
        ),
        ("exp_overflow.png", "text_exp_overflow"),
        ("success.png", "element_enhancement_ce_success"),
        (
            "after_enhancement_ready.png",
            "element_enhancement_ce_stripe",
        ),
        (
            "after_enhancement_ready.png",
            "button_enhancement_ready",
        ),
    ),
)
@pytest.mark.parametrize("width", (1280, 1600, 1920, 2560))
def test_craft_essence_enhancement_templates_respect_reference_width(cv_session, fixture, element, width):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture(fixture)
    assert img is not None
    if width != img.shape[1]:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))

    result = cv_elements._find_element_by_name(
        cv_session.ocr_service, cv_session.settings, cv_session.store, img, "CraftEssenceEnhancement", element
    )

    if width < 1920 and element == "button_enhancement_ready" and not result["found"]:
        # The runner also accepts button shape + luminance (see
        # classify_enhancement_button). Keep the direct 1080p baseline strict.
        region = {"x": 0.8, "y": 0.87, "w": 0.19, "h": 0.12}
        assert result["score"] >= 0.90
        assert cv_sampling._read_region_luma(img, region)["meanLuma"] >= 145
    else:
        assert result["found"], (fixture, element, width, result)


@pytest.mark.parametrize("width", (1920, 2560))
@pytest.mark.parametrize(
    "fixture",
    (
        "main_selected_not_ready.png",
        "select_ce_filter.png",
        "select_ce_order.png",
    ),
)
def test_craft_essence_recommend_dialog_probe_rejects_other_states(cv_session, fixture, width):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture(fixture)
    if width != img.shape[1]:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))

    result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "CraftEssenceEnhancement",
        "dialog_enhancement_ce_recommend_material",
    )

    assert result["found"] is False


@pytest.mark.parametrize("width", (1920, 2560))
def test_craft_essence_scroll_end_probe_rejects_top_of_list(cv_session, width):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("inventory_ascending.png")
    if width != img.shape[1]:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))

    result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "CraftEssenceEnhancement",
        "element_enhancement_ce_scroll_end",
    )

    assert result["found"] is False


@pytest.mark.parametrize("width", (1280, 1920, 2560))
def test_craft_essence_scroll_end_probe_recognizes_captured_bottom_of_list(cv_session, width):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("inventory_bottom_sparse.png")
    if width != img.shape[1]:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))

    result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "CraftEssenceEnhancement",
        "element_enhancement_ce_scroll_end",
    )
    assert result["found"], result


@pytest.mark.parametrize("width", (1920, 2560))
@pytest.mark.parametrize(
    ("fixture", "expected_y", "expected_at_top"),
    (
        ("select_ce_filter.png", 0.145, True),
        ("select_ce_filter_non_top.png", 0.269, False),
    ),
)
def test_craft_essence_filter_scrollbar_probe_distinguishes_top_position(
    cv_session, width, fixture, expected_y, expected_at_top
):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture(fixture)
    if width != img.shape[1]:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))

    result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "CraftEssenceEnhancement",
        "scroll_bar_enhancement_filter",
    )

    assert result["found"] is True
    assert result["y"] == pytest.approx(expected_y, abs=0.002)
    assert (result["y"] <= 0.16) is expected_at_top


@pytest.mark.parametrize("width", (1280, 1600, 1920, 2560))
@pytest.mark.parametrize(
    ("fixture", "element"),
    (
        ("main_selected_not_ready.png", "dialog_enhancement_ce_confirm"),
        ("recommend_dialog_auto_on.png", "dialog_enhancement_ce_confirm"),
        ("enhanced_material_warning.png", "dialog_enhancement_ce_confirm"),
        ("main_selected_not_ready.png", "dialog_enhancement_ce_confirm_compact"),
        ("recommend_dialog_auto_on.png", "dialog_enhancement_ce_confirm_compact"),
        ("enhanced_material_warning.png", "dialog_enhancement_ce_confirm_compact"),
        ("main_selected_not_ready.png", "element_enhancement_ce_success"),
        ("confirm.png", "element_enhancement_ce_success"),
        ("success.png", "text_exp_overflow"),
        ("confirm.png", "text_exp_overflow"),
    ),
)
def test_craft_essence_enhancement_cycle_probes_reject_other_states(cv_session, fixture, element, width):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture(fixture)
    if width != img.shape[1]:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))

    result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "CraftEssenceEnhancement",
        element,
    )

    assert result["found"] is False


@pytest.mark.parametrize("width", (1920, 2560))
@pytest.mark.parametrize(
    "normal_fixture",
    (
        "confirm.png",
        "main_selected_not_ready.png",
        "recommend_dialog_auto_on.png",
    ),
)
def test_craft_essence_enhanced_material_warning_probe_is_strict(cv_session, normal_fixture, width):
    _load_craft_essence_enhancement_assets(cv_session)
    warning = _ce_enhancement_fixture("enhanced_material_warning.png")
    normal = _ce_enhancement_fixture(normal_fixture)
    if width != warning.shape[1]:
        warning = cv2.resize(warning, (width, int(warning.shape[0] * width / warning.shape[1])))
        normal = cv2.resize(normal, (width, int(normal.shape[0] * width / normal.shape[1])))

    warning_result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        warning,
        "CraftEssenceEnhancement",
        "dialog_enhancement_ce_enhanced_material_warning",
    )
    normal_result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        normal,
        "CraftEssenceEnhancement",
        "dialog_enhancement_ce_enhanced_material_warning",
    )

    assert warning_result["found"] is True
    assert normal_result["found"] is False


@pytest.mark.parametrize("width", (1920, 2560))
@pytest.mark.parametrize(
    "normal_fixture",
    (
        "inventory_ascending.png",
        "inventory_strategy.png",
        "select_exp.png",
    ),
)
def test_craft_essence_lock_mode_probe_is_strict(cv_session, width, normal_fixture):
    _load_craft_essence_enhancement_assets(cv_session)
    active = _ce_enhancement_fixture("lock_mode.png")
    normal = _ce_enhancement_fixture(normal_fixture)
    if width != active.shape[1]:
        height = int(active.shape[0] * width / active.shape[1])
        active = cv2.resize(active, (width, height))
        normal = cv2.resize(normal, (width, height))

    active_result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        active,
        "CraftEssenceEnhancement",
        "button_enhancement_ce_lock_mode_active",
    )
    normal_result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        normal,
        "CraftEssenceEnhancement",
        "button_enhancement_ce_lock_mode_active",
    )

    assert active_result["found"] is True
    assert active_result["score"] >= 0.95
    assert normal_result["found"] is False
    assert active_result["score"] >= normal_result["score"] + 0.1


@pytest.mark.parametrize("width", (1920, 2560))
def test_craft_essence_success_result_is_not_ready(cv_session, width):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("success.png")
    if width != img.shape[1]:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))

    result = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "CraftEssenceEnhancement",
        "button_enhancement_ready",
    )

    assert result["found"] is False


@pytest.mark.parametrize("width", (1920, 2560))
@pytest.mark.parametrize(
    ("fixture", "is_ready"),
    (
        ("main.png", False),
        ("main_selected_not_ready.png", False),
        ("recommend_executed_ready.png", True),
        ("after_enhancement_ready.png", True),
    ),
)
def test_craft_essence_enhancement_button_luma_separates_ready_state(cv_session, fixture, is_ready, width):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture(fixture)
    if width != img.shape[1]:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))

    result = cv_sampling._read_region_luma(
        img,
        {"x": 0.8, "y": 0.87, "w": 0.19, "h": 0.12},
    )
    button = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "CraftEssenceEnhancement",
        "button_enhancement_ready",
    )

    assert result["ok"] is True
    assert button["score"] >= 0.9
    if is_ready:
        assert result["meanLuma"] >= 145.0
    else:
        assert result["meanLuma"] <= 125.0


@pytest.mark.parametrize("width", (1920, 2560))
def test_craft_essence_success_result_has_no_enhancement_button_shape(cv_session, width):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("success.png")
    if width != img.shape[1]:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))

    button = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        img,
        "CraftEssenceEnhancement",
        "button_enhancement_ready",
    )

    assert button["score"] < 0.9


def test_craft_essence_filter_toggle_scores_pin_target_states(cv_session):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("select_ce_filter.png")
    expected = {5: "off", 4: "off", 3: "off", 2: "on", 1: "on"}

    for rarity, target in expected.items():
        opposite = "off" if target == "on" else "on"
        target_result = cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            img,
            "CraftEssenceEnhancement",
            f"rarity_{rarity}_filter_{target}",
        )
        opposite_result = cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            img,
            "CraftEssenceEnhancement",
            f"rarity_{rarity}_filter_{opposite}",
        )
        assert target_result["score"] >= 0.9
        assert target_result["score"] >= opposite_result["score"] + 0.04


@pytest.mark.parametrize("width", (1920, 2560))
def test_craft_essence_filter_toggle_luma_separates_blue_and_white_states(width):
    img = _ce_enhancement_fixture("select_ce_filter.png")
    if width != img.shape[1]:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))
    expected = {5: False, 4: False, 3: False, 2: True, 1: True}
    regions = {
        5: {"x": 0.231, "y": 0.305, "w": 0.030, "h": 0.041},
        4: {"x": 0.380, "y": 0.305, "w": 0.030, "h": 0.041},
        3: {"x": 0.525, "y": 0.305, "w": 0.030, "h": 0.041},
        2: {"x": 0.675, "y": 0.305, "w": 0.030, "h": 0.041},
        1: {"x": 0.820, "y": 0.305, "w": 0.030, "h": 0.041},
    }

    for rarity, is_on in expected.items():
        result = cv_sampling._read_region_luma(img, regions[rarity])
        assert result["ok"] is True
        if is_on:
            assert result["meanLuma"] >= 180.0
        else:
            assert result["meanLuma"] <= 145.0


@pytest.mark.parametrize("width", (1920, 2560))
def test_craft_essence_recommend_material_filters_use_expected_states(width):
    img = _ce_enhancement_fixture("recommend_dialog_auto_off.png")
    if width != img.shape[1]:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))
    expected = {
        "1-star": (True, {"x": 0.225, "y": 0.472, "w": 0.025, "h": 0.040}),
        "2-star": (True, {"x": 0.363, "y": 0.472, "w": 0.025, "h": 0.040}),
        "3-star": (False, {"x": 0.505, "y": 0.472, "w": 0.025, "h": 0.040}),
        "4-star": (False, {"x": 0.637, "y": 0.472, "w": 0.025, "h": 0.040}),
        "5-star": (False, {"x": 0.775, "y": 0.472, "w": 0.025, "h": 0.040}),
        "unenhanced": (True, {"x": 0.225, "y": 0.580, "w": 0.025, "h": 0.040}),
        "enhanced": (False, {"x": 0.363, "y": 0.580, "w": 0.025, "h": 0.040}),
    }

    for label, (is_on, region) in expected.items():
        result = cv_sampling._read_region_luma(img, region)
        assert result["ok"] is True, label
        if is_on:
            assert result["meanLuma"] >= 180.0, (label, result)
        else:
            assert result["meanLuma"] <= 145.0, (label, result)


@pytest.mark.parametrize("width", (1920, 2560))
def test_craft_essence_recommend_auto_config_saturation_separates_states(width):
    region = {"x": 0.601, "y": 0.685, "w": 0.047, "h": 0.090}
    results = {}
    for state in ("off", "on"):
        img = _ce_enhancement_fixture(f"recommend_dialog_auto_{state}.png")
        if width != img.shape[1]:
            img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))
        results[state] = cv_sampling._read_region_luma(img, region)

    assert results["off"]["meanSaturation"] <= 70.0
    assert results["on"]["meanSaturation"] >= 110.0


@pytest.mark.parametrize("width", (1920, 2560))
@pytest.mark.parametrize(
    "fixture",
    ("main.png", "main_selected_not_ready.png"),
)
def test_craft_essence_main_without_materials_is_not_ready(cv_session, width, fixture):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture(fixture)
    if width != img.shape[1]:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))

    results = {
        element: cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            img,
            "CraftEssenceEnhancement",
            element,
        )
        for element in (
            "icon_enhancement_result",
            "element_enhancement_ce_stripe",
            "element_enhancement_new",
            "button_enhancement_ready",
        )
    }

    assert results["icon_enhancement_result"]["found"] is True
    assert results["element_enhancement_ce_stripe"]["found"] is True
    assert results["element_enhancement_new"]["found"] is (fixture == "main.png")
    assert results["button_enhancement_ready"]["found"] is False


@pytest.mark.parametrize("width", (1920, 2560))
def test_find_item_grid_returns_first_craft_essence_cell(cv_session, width):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("select_ce.png")
    if width != img.shape[1]:
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))

    result = cv_grid._find_item_grid(
        cv_session.store,
        img,
        {
            "anchorTemplateKey": "enhancement_ce/item_ce_bar_bronze",
            "anchorTemplateReferenceWidth": 1920,
            "region": {"x": 0.055, "y": 0.251, "w": 0.755, "h": 0.747},
        },
    )

    assert result["found"]
    assert len(result["anchors"]) == 21
    assert len(result["gridCells"]) == 21
    first = result["gridCells"][0]
    assert (first["row"], first["col"]) == (0, 0)
    assert first["region"]["x"] == pytest.approx(0.0564, abs=0.002)
    assert first["region"]["y"] == pytest.approx(0.2616, abs=0.002)


@pytest.mark.parametrize(
    ("text", "expected"),
    (
        ("等级44/50", (44, 50)),
        ("等级11/\n55", (11, 55)),
        ("等级9755", (9, 55)),
        ("等级1715", (1, 15)),
        ("等级6/550", None),
        ("755", None),
        ("等级1/100", (1, 100)),
        ("999/100", None),
    ),
)
def test_parse_ce_level_text_is_limited_to_known_strategy_caps(text, expected):
    assert cv_craft_essence._parse_ce_level_text(text) == expected


@pytest.mark.parametrize(
    ("text", "expected"),
    (
        ("等级1/10", (1, 10)),
        ("1110", (1, 10)),
        ("32150", (32, 50)),
        ("等级15/100", (15, 100)),
        ("151100", (15, 100)),
        ("991100", (99, 100)),
        ("100/100", (100, 100)),
        ("10/2 120", (10, 20)),
        ("等级10/2\n120", (10, 20)),
        ("等级1/15", None),
        ("32/55", None),
        ("32155", None),
        ("999/100", None),
        ("10/3 120", None),
        ("10/2 150", None),
        ("10/2 125", None),
        ("10/2120", None),
        ("10/2 120 50", None),
        ("30/2 120", None),
    ),
)
def test_parse_ce_main_level_text_only_accepts_strategy_target_caps(text, expected):
    assert cv_craft_essence._parse_ce_main_level_text(text) == expected


@pytest.mark.parametrize(
    ("text", "expected"),
    (
        ("110", 10),
        ("120", 20),
        ("31 120", 20),
        ("150", 50),
        ("1100", 100),
        ("31 120 120", 20),
        ("110 120", None),
        ("199", None),
        ("3120", None),
        ("1203", None),
        ("等级120", None),
        ("120/20", None),
    ),
)
def test_parse_ce_main_cap_only_requires_unique_exact_token(text, expected):
    assert cv_craft_essence._parse_ce_main_cap_only_text(text) == expected


def test_read_craft_essence_main_reads_non_five_star_target(cv_session):
    img = _ce_enhancement_fixture("main_selected_not_ready.png")
    result = cv_craft_essence._read_craft_essence_main_target(cv_session.ocr_service, img)

    assert result["found"] is True
    assert result["level"] == 32
    assert result["levelCap"] == 50


def test_read_craft_essence_main_reads_one_star_base(cv_session, monkeypatch):
    monkeypatch.setattr(
        cv_craft_essence,
        "_ocr_region",
        lambda _ocr_service, _img, _region, **_kwargs: {
            "fragments": [{"text": "等级1/10", "ocrConfidence": 0.99}],
            "fullText": "等级1/10",
        },
    )

    result = cv_craft_essence._read_craft_essence_main_target(
        cv_session.ocr_service, np.zeros((1080, 1920, 3), dtype=np.uint8)
    )

    assert result["found"] is True
    assert result["level"] == 1
    assert result["levelCap"] == 10


def test_read_craft_essence_main_recovers_split_repeated_level_ocr(cv_session, monkeypatch):
    monkeypatch.setattr(
        cv_craft_essence,
        "_ocr_region",
        lambda _ocr_service, _img, _region, **_kwargs: {
            "fragments": [
                {"text": "10/2", "ocrConfidence": 0.99},
                {"text": "120", "ocrConfidence": 0.99},
            ],
            "fullText": "10/2 120",
        },
    )

    result = cv_craft_essence._read_craft_essence_main_target(
        cv_session.ocr_service, np.zeros((1080, 1920, 3), dtype=np.uint8)
    )

    assert result["found"] is True
    assert result["level"] == 10
    assert result["levelCap"] == 20


def test_read_craft_essence_main_retries_incomplete_ocr_with_upscale(
    cv_session,
    monkeypatch,
):
    scales = []

    def fake_ocr(_ocr_service, _img, _region, *, scale=1.0):
        scales.append(scale)
        text = "120" if scale == 1.0 else "等级13/20"
        return {
            "fragments": [{"text": text, "ocrConfidence": 0.99}],
            "fullText": text,
        }

    monkeypatch.setattr(cv_craft_essence, "_ocr_region", fake_ocr)

    result = cv_craft_essence._read_craft_essence_main_target(
        cv_session.ocr_service, np.zeros((1080, 1920, 3), dtype=np.uint8)
    )

    assert result["found"] is True
    assert result["level"] == 13
    assert result["levelCap"] == 20
    assert scales == [1.0, 1.5]


def test_read_craft_essence_main_reports_cap_from_incomplete_upscaled_reads(
    cv_session,
    monkeypatch,
):
    scales = []

    def fake_ocr(_ocr_service, _img, _region, *, scale=1.0):
        scales.append(scale)
        return {
            "fragments": [{"text": "120", "ocrConfidence": 0.99}],
            "fullText": "120",
        }

    monkeypatch.setattr(cv_craft_essence, "_ocr_region", fake_ocr)

    result = cv_craft_essence._read_craft_essence_main_target(
        cv_session.ocr_service, np.zeros((1080, 1920, 3), dtype=np.uint8)
    )

    assert result["found"] is False
    assert result["level"] is None
    assert result["levelCap"] == 20
    assert result["text"] == "120"
    assert scales == [1.0, 1.5, 2.5]


def test_read_craft_essence_main_reports_cap_from_split_ocr_tokens(
    cv_session,
    monkeypatch,
):
    monkeypatch.setattr(
        cv_craft_essence,
        "_ocr_region",
        lambda _ocr_service, _img, _region, **_kwargs: {
            "fragments": [
                {"text": "31", "ocrConfidence": 0.99},
                {"text": "120", "ocrConfidence": 0.99},
            ],
            "fullText": "31 120",
        },
    )

    result = cv_craft_essence._read_craft_essence_main_target(
        cv_session.ocr_service, np.zeros((1080, 1920, 3), dtype=np.uint8)
    )

    assert result["found"] is False
    assert result["level"] is None
    assert result["levelCap"] == 20
    assert result["text"] == "31 120"


def test_read_craft_essence_main_rejects_ambiguous_cap_only_evidence(
    cv_session,
    monkeypatch,
):
    def fake_ocr(_ocr_service, _img, _region, *, scale=1.0):
        text = "120" if scale == 1.0 else "150"
        return {
            "fragments": [{"text": text, "ocrConfidence": 0.99}],
            "fullText": text,
        }

    monkeypatch.setattr(cv_craft_essence, "_ocr_region", fake_ocr)

    result = cv_craft_essence._read_craft_essence_main_target(
        cv_session.ocr_service, np.zeros((1080, 1920, 3), dtype=np.uint8)
    )

    assert result["found"] is False
    assert result["level"] is None
    assert result["levelCap"] is None


def test_read_craft_essence_main_rejects_unknown_cap(cv_session, monkeypatch):
    monkeypatch.setattr(
        cv_craft_essence,
        "_ocr_region",
        lambda _ocr_service, _img, _region, **_kwargs: {
            "fragments": [{"text": "等级1/99", "ocrConfidence": 0.99}],
            "fullText": "等级1/99",
        },
    )

    result = cv_craft_essence._read_craft_essence_main_target(
        cv_session.ocr_service, np.zeros((1080, 1920, 3), dtype=np.uint8)
    )

    assert result["found"] is False
    assert result["level"] is None
    assert result["levelCap"] is None


@pytest.mark.parametrize("width", [1920, 2560])
def test_current_bomb_base_is_read_under_remove_button(cv_session, width):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("cn_selected_bomb_base.png")
    if width != img.shape[1]:
        img = cv2.resize(img, (width, width * 9 // 16), interpolation=cv2.INTER_CUBIC)

    result = cv_craft_essence._read_craft_essence_grid(
        cv_session.ocr_service, cv_session.store, img,
        {"anchorTemplateKey": "enhancement_ce/item_ce_bar_bronze", "anchorTemplateReferenceWidth": 1920},
    )

    assert result["found"]
    assert len(result["cells"]) == 21
    first, selected, third = result["cells"][:3]
    assert [(cell["row"], cell["col"]) for cell in result["cells"] if cell["currentTarget"]] == [(0, 1)]
    assert (selected["level"], selected["levelCap"], selected["limitBreaks"]) == (6, 50, 4)
    assert selected["rarity"] == 1 and not selected["locked"] and selected["valid"]
    assert first["level"] == 40 and third["levelCap"] == 10
    assert (int(selected["artFingerprint"], 16) ^ int(third["artFingerprint"], 16)).bit_count() <= 4


def test_read_craft_essence_grid_reads_level_breaks_lock_and_art(cv_session):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("inventory_strategy.png")

    result = cv_craft_essence._read_craft_essence_grid(
        cv_session.ocr_service,
        cv_session.store,
        img,
        {
            "anchorTemplateKey": "enhancement_ce/item_ce_bar_bronze",
            "anchorTemplateReferenceWidth": 1920,
            "region": {"x": 0.055, "y": 0.251, "w": 0.755, "h": 0.747},
        },
    )

    assert result["found"] is True
    assert result["diagnostics"]["invalidCellCount"] == 0
    assert len(result["cells"]) == 21
    assert [
        (cell["level"], cell["levelCap"], cell["rarity"], cell["limitBreaks"])
        for cell in result["cells"][:11]
    ] == [
        (44, 50, 1, 4),
        (11, 55, 2, 4),
        (11, 55, 2, 4),
        (9, 55, 2, 4),
        (9, 55, 2, 4),
        (9, 55, 2, 4),
        (6, 50, 1, 4),
        (6, 50, 1, 4),
        (6, 50, 1, 4),
        (6, 50, 1, 4),
        (6, 50, 1, 4),
    ]
    assert [cell["locked"] for cell in result["cells"]] == [True] * 11 + [False] * 10
    assert not any(cell["currentTarget"] for cell in result["cells"])
    assert min(cell["lockScore"] for cell in result["cells"][:11]) >= 0.70
    assert max(cell["lockScore"] for cell in result["cells"][11:]) <= 0.45
    assert result["cells"][0]["artFingerprint"] == result["cells"][6]["artFingerprint"]
    assert result["cells"][0]["artFingerprint"] != result["cells"][1]["artFingerprint"]
    assert result["diagnostics"]["scrollbarThumbY"] < 0.40
    assert result["diagnostics"]["scrollbarThumbTopY"] == pytest.approx(0.275, abs=0.005)


def test_recognize_ce_cell_levels_reads_whole_labels_at_2560px(cv_session):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("inventory_strategy.png")
    cmd = {
        "anchorTemplateKey": "enhancement_ce/item_ce_bar_bronze",
        "anchorTemplateReferenceWidth": 1920,
        "region": {"x": 0.055, "y": 0.251, "w": 0.755, "h": 0.747},
    }
    grid = cv_grid._find_item_grid(cv_session.store, img, cmd)
    cells = grid["gridCells"]
    img = cv2.resize(img, (2560, 1440))
    levels = cv_craft_essence._recognize_ce_cell_levels(cv_session.ocr_service, img, cells)
    assert len(levels) == 21
    assert [levels[index][0] for index in range(11)] == (
        [(44, 50)] + [(11, 55)] * 2 + [(9, 55)] * 3 + [(6, 50)] * 5
    )
    assert all(levels[index][0] == (1, 15) for index in range(11, 21))


def test_recognize_ce_cell_levels_requires_complete_confident_known_levels(cv_session, monkeypatch):
    reads = [
        ("级11/55", 0.99),
        ("等级1/15", 0.95),
        ("等级11/55", 0.79),
        ("等级56/55", 0.99),
        ("等级1/99", 0.99),
        ("1155", 0.99),
        ("级11 1/55", 0.99),
        ("11/55 1/55", 0.99),
    ]

    class FakeOCR:
        def text_recognizer(self, crops):
            assert len(crops) == len(reads)
            assert all(crop.size for crop in crops)
            return reads, 0.01

    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", FakeOCR)
    cells = [{"region": {"x": 0.1, "y": 0.2, "w": 0.1, "h": 0.2}}] * len(reads)
    assert cv_craft_essence._recognize_ce_cell_levels(
        cv_session.ocr_service, np.zeros((1080, 1920, 3), dtype=np.uint8), cells
    ) == {
        0: ((11, 55), 0.99, "级11/55"),
        1: ((1, 15), 0.95, "等级1/15"),
    }


@pytest.mark.parametrize("mode", ("missing", "failure", "short_batch"))
def test_recognize_ce_cell_levels_preserves_detector_fallback(cv_session, monkeypatch, mode):
    class FakeOCR:
        def text_recognizer(self, _crops):
            if mode == "failure":
                raise RuntimeError("worker failed")
            return [], 0.01

    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: None if mode == "missing" else FakeOCR())
    cells = [{"region": {"x": 0.1, "y": 0.2, "w": 0.1, "h": 0.2}}]
    assert (
        cv_craft_essence._recognize_ce_cell_levels(
            cv_session.ocr_service, np.zeros((1080, 1920, 3), dtype=np.uint8), cells
        )
        == {}
    )


def test_read_craft_essence_material_grid_never_marks_unlocked_food_as_locked(cv_session):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("select_exp.png")

    result = cv_craft_essence._read_craft_essence_grid(
        cv_session.ocr_service,
        cv_session.store,
        img,
        {
            "anchorTemplateKey": "enhancement_ce/item_ce_bar_bronze",
            "anchorTemplateReferenceWidth": 1920,
            "region": {"x": 0.055, "y": 0.251, "w": 0.755, "h": 0.747},
        },
    )

    assert result["found"] is True
    assert (result["cells"][0]["level"], result["cells"][0]["levelCap"]) == (6, 50)
    assert result["cells"][0]["locked"] is True
    for cell in result["cells"][1:]:
        assert (cell["level"], cell["levelCap"], cell["rarity"]) == (1, 10, 1)
        assert cell["locked"] is False
        assert cell["lockScore"] < 0.70


def test_read_craft_essence_grid_drops_extrapolated_empty_bottom_slots(cv_session):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("inventory_bottom_sparse.png")

    result = cv_craft_essence._read_craft_essence_grid(
        cv_session.ocr_service,
        cv_session.store,
        img,
        {
            "anchorTemplateKey": "enhancement_ce/item_ce_bar_bronze",
            "anchorTemplateReferenceWidth": 1920,
            "region": {"x": 0.055, "y": 0.251, "w": 0.755, "h": 0.747},
        },
    )

    assert result["found"] is True
    assert result["diagnostics"]["gridCellCount"] == 21
    assert result["diagnostics"]["visibleCellCount"] == 16
    assert result["diagnostics"]["invalidCellCount"] == 0
    assert result["diagnostics"]["scrollbarThumbY"] > 0.85
    assert result["diagnostics"]["scrollbarThumbTopY"] > 0.75
    assert len(result["cells"]) == 16
    selected = result["cells"][-1]
    assert (selected["row"], selected["col"]) == (2, 1)
    assert selected["currentTarget"] and selected["locked"]
    assert (selected["level"], selected["levelCap"]) == (44, 50)
    assert (
        sum(
            cell["level"] == 1 and cell["levelCap"] == 10 and cell["rarity"] == 1 and not cell["locked"]
            for cell in result["cells"]
        )
        == 5
    )


def test_read_craft_essence_material_grid_marks_only_same_target_food(cv_session):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture("material_same_target_markers.png")

    result = cv_craft_essence._read_craft_essence_grid(
        cv_session.ocr_service,
        cv_session.store,
        img,
        {
            "anchorTemplateKey": "enhancement_ce/item_ce_bar_bronze",
            "anchorTemplateReferenceWidth": 1920,
            "region": {"x": 0.055, "y": 0.251, "w": 0.755, "h": 0.747},
        },
    )

    assert result["found"] is True
    same_target = [cell for cell in result["cells"] if cell["sameAsTarget"]]
    assert len(same_target) == 4
    assert all(
        cell["level"] == 1
        and cell["levelCap"] == 10
        and cell["rarity"] == 1
        and not cell["locked"]
        and cell["sameAsTargetText"] == "突破极限"
        and cell["sameAsTargetConfidence"] >= result["diagnostics"]["sameTargetOcrMinConfidence"]
        and cell["sameAsTargetScore"] >= result["diagnostics"]["sameTargetMinScore"]
        for cell in same_target
    )
    assert (
        max(cell["sameAsTargetScore"] for cell in result["cells"] if not cell["sameAsTarget"])
        < result["diagnostics"]["sameTargetMinScore"]
    )


@pytest.mark.parametrize(
    "fixture",
    (
        "inventory_strategy.png",
        "select_ce_with_existing_target.png",
    ),
)
def test_read_craft_essence_grid_rejects_yellow_art_without_same_target_text(
    cv_session,
    fixture,
):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture(fixture)

    result = cv_craft_essence._read_craft_essence_grid(
        cv_session.ocr_service,
        cv_session.store,
        img,
        {
            "anchorTemplateKey": "enhancement_ce/item_ce_bar_bronze",
            "anchorTemplateReferenceWidth": 1920,
            "region": {"x": 0.055, "y": 0.251, "w": 0.755, "h": 0.747},
        },
    )

    assert result["found"] is True
    assert (
        max(cell["sameAsTargetScore"] for cell in result["cells"])
        >= (result["diagnostics"]["sameTargetMinScore"])
    )
    assert all(not cell["sameAsTarget"] for cell in result["cells"])
    assert all(cell["sameAsTargetText"] == "" for cell in result["cells"])


@pytest.mark.parametrize(
    "fixture",
    (
        "inventory_clipped_rows.png",
        "inventory_clipped_rows_live.png",
        "inventory_clipped_rows_next.png",
    ),
)
def test_read_craft_essence_grid_drops_clipped_rows_during_scroll(cv_session, fixture):
    _load_craft_essence_enhancement_assets(cv_session)
    img = _ce_enhancement_fixture(fixture)

    result = cv_craft_essence._read_craft_essence_grid(
        cv_session.ocr_service,
        cv_session.store,
        img,
        {
            "anchorTemplateKey": "enhancement_ce/item_ce_bar_bronze",
            "anchorTemplateReferenceWidth": 1920,
            "region": {"x": 0.055, "y": 0.251, "w": 0.755, "h": 0.747},
        },
    )

    assert result["found"] is True
    assert result["diagnostics"]["invalidCellCount"] == 0
    assert len(result["cells"]) == 21
    assert all(
        cell["level"] == 1 and cell["levelCap"] == 15 and cell["rarity"] == 2 and not cell["locked"]
        for cell in result["cells"]
    )
