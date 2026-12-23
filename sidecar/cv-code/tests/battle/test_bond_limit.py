"""Bond cap pages read from masked 1920x1080 CN captures."""

import cv2
import pytest

from mash_cv.battle import bond_limit
from mash_cv.commands import detection

from ..paths import CN_TEMPLATES, SCREENSHOTS

CAPTURES = SCREENSHOTS / "bond_limit"
# Projects store collection numbers, not the internal servant ids.
OBERON, LANCER, SABER, LANCER_ALTER = 316, 119, 2, 78
ISHTAR_ARCHER, ISHTAR_RIDER = 142, 182
CATALOG = [
    {"collectionNo": OBERON, "nameCN": "奥伯龙", "className": "pretender"},
    {"collectionNo": LANCER, "nameCN": "阿尔托莉雅·潘德拉贡", "className": "lancer"},
    {"collectionNo": SABER, "nameCN": "阿尔托莉雅·潘德拉贡", "className": "saber"},
    {"collectionNo": LANCER_ALTER, "nameCN": "阿尔托莉雅·潘德拉贡〔Alter〕", "className": "lancer"},
    {"collectionNo": ISHTAR_ARCHER, "nameCN": "伊什塔尔", "className": "archer"},
    {"collectionNo": ISHTAR_RIDER, "nameCN": "伊什塔尔", "className": "rider"},
]


@pytest.fixture
def read_page(cv_session):
    cv_session.ocr_service.set_server("CN")
    cv_session.catalogs.servant_catalog_cache = CATALOG

    def read(name, servant_id=OBERON):
        image = cv2.imread(str(CAPTURES / f"{name}.jpg"))
        return bond_limit._read_bond_limit_page(cv_session.catalogs, cv_session.ocr_service, image, servant_id)

    return read


def test_detail_below_the_cap_has_no_release_button(read_page):
    page = read_page("cn_detail_growing")
    assert (page["page"], page["level"], page["cap"]) == ("detail", 12, 13)
    assert page["servantMatched"] and page["button"] is None


def test_detail_at_level_120_has_no_button_at_all(read_page):
    page = read_page("cn_detail_level_120", ISHTAR_ARCHER)
    assert (page["page"], page["level"], page["cap"]) == ("detail", 10, 11)
    assert page["servantMatched"] and page["button"] is None
    assert not read_page("cn_detail_level_120", ISHTAR_RIDER)["servantMatched"]


def test_detail_at_the_cap_waits_for_the_release_button(cv_session, read_page, monkeypatch):
    read_lines = bond_limit._read_lines

    def without_button(ocr_service, img, regions):
        lines = read_lines(ocr_service, img, regions)
        return ["" if region is bond_limit.DETAIL_BUTTON_REGION else line for region, line in zip(regions, lines)]

    monkeypatch.setattr(bond_limit, "_read_lines", without_button)
    assert read_page("cn_detail_at_cap", LANCER) == {"page": "other"}


def test_detail_at_the_cap_offers_the_release_button(read_page):
    page = read_page("cn_detail_at_cap", LANCER)
    assert (page["page"], page["level"], page["cap"]) == ("detail", 10, 10)
    assert page["servantMatched"]
    assert page["button"]["x"] == pytest.approx(1709 / 1920, abs=0.02)
    assert page["button"]["y"] == pytest.approx(952 / 1080, abs=0.02)


@pytest.mark.parametrize(
    ("name", "cap", "qp_required", "qp_owned"),
    [("cn_release", 10, 10_000_000, 2_111_040_902), ("cn_release_13", 13, 16_000_000, 2_129_576_776)],
)
def test_release_page_reports_the_cost_before_anything_is_spent(read_page, name, cap, qp_required, qp_owned):
    page = read_page(name)
    button = page.pop("button")
    assert page == {
        "page": "release", "level": cap, "cap": cap, "nextCap": cap + 1, "required": 1, "owned": 33,
        "qpRequired": qp_required, "qpOwned": qp_owned,
    }
    assert button["x"] == pytest.approx(1709 / 1920, abs=0.02)


def test_confirmation_repeats_the_cost_and_locates_the_accept_button(read_page):
    page = read_page("cn_release_confirm")
    button = page.pop("button")
    assert page == {"page": "confirm", "qpRequired": 16_000_000}
    # The accept button sits on the right; cancel is at x = 0.35.
    assert button["x"] == pytest.approx(1259 / 1920, abs=0.02)
    assert button["y"] == pytest.approx(888 / 1080, abs=0.02)


def test_result_page_reports_the_raised_cap(read_page):
    page = read_page("cn_release_result")
    assert (page["page"], page["level"], page["cap"]) == ("result", 13, 14)
    assert page["button"]["y"] > 0.9


def test_release_page_without_a_full_bond_offers_no_next_cap(read_page):
    page = read_page("cn_release_insufficient")
    assert (page["page"], page["cap"], page["nextCap"], page["owned"]) == ("release", 14, None, 32)


def test_unrelated_pages_are_not_mistaken_for_cap_pages(read_page):
    assert read_page("cn_quest_list_last_played") == {"page": "other"}
    assert read_page("cn_bond_columns") == {"page": "other"}


@pytest.mark.parametrize(
    ("title", "servant_id", "matched"),
    [
        ("阿尔托莉雅·潘德拉贡枪兵", LANCER, True),
        ("阿尔托莉雅·潘德拉贡枪兵", SABER, False),
        ("阿尔托莉雅·潘德拉贡枪兵", LANCER_ALTER, False),
        ("阿尔托莉雅·潘德拉贡[Alter]枪兵", LANCER_ALTER, True),
        ("阿尔托莉雅·潘德拉贡[Alter]枪兵", LANCER, False),
        ("奥伯龙身披角色者", LANCER, False),
        ("奥伯龙身披角色者", 2800100, False),
        ("", OBERON, False),
    ],
)
def test_same_name_variants_are_told_apart(cv_session, title, servant_id, matched):
    cv_session.catalogs.servant_catalog_cache = CATALOG
    assert bond_limit._servant_on_page(cv_session.catalogs, title, servant_id) is matched


def test_bond_columns_separate_capped_servants_from_growing_ones(cv_session):
    cv_session.ocr_service.set_server("CN")
    image = cv2.imread(str(CAPTURES / "cn_bond_columns.jpg"))
    result = bond_limit._read_bond_columns(cv_session.ocr_service, image, [0, 1, 2, 3, 4, 5])
    assert result == {"columns": ["gaining", "gaining", "gaining", "gaining", "max", None]}
    blank = bond_limit._read_bond_columns(cv_session.ocr_service, image * 0, [0])
    assert blank == {"columns": [None]}


@pytest.mark.parametrize("width", [1920, 2560])
def test_last_played_card_is_found_only_on_the_quest_list(cv_session, tmp_path, width):
    cv_session.store.load_templates(CN_TEMPLATES)

    def find(relative):
        image = cv2.imread(str(SCREENSHOTS / relative))
        path = tmp_path / "frame.png"
        cv2.imwrite(str(path), cv2.resize(image, (width, width * 9 // 16)))
        return detection.find_element(
            cv_session,
            {
                "templateKey": "quest/text_last_played", "templateReferenceWidth": 1920, "threshold": 0.8,
                "region": {"x": 0.3, "y": 0.1, "w": 0.65, "h": 0.8}, "imagePath": str(path),
            },
        )

    match = find("bond_limit/cn_quest_list_last_played.jpg")
    assert match["found"], match
    assert match["x"] == pytest.approx(983 / 1920, abs=0.01)
    assert match["y"] == pytest.approx(270 / 1080, abs=0.01)
    assert not find("team/cn_confirm_battle_start.png")["found"]
    assert not find("battle_result/continue.png")["found"]
