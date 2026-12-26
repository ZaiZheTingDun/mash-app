"""Bond cap pages read from 1920x1080 CN captures."""

import cv2
import pytest

from mash_cv.battle import bond_limit
from mash_cv.commands import detection

from ..paths import CN_TEMPLATES, SCREENSHOTS

CAPTURES = SCREENSHOTS / "bond_limit"
# Projects store collection numbers, not the internal servant ids.
OBERON, LANCER, SABER, LANCER_ALTER, MASH = 316, 119, 2, 78, 1
ISHTAR_ARCHER, ISHTAR_RIDER = 142, 182
U_OLGA_MARIE = 444
CATALOG = [
    {"collectionNo": MASH, "nameCN": "玛修·基列莱特", "className": "shielder"},
    {"collectionNo": OBERON, "nameCN": "奥伯龙", "className": "pretender"},
    {"collectionNo": LANCER, "nameCN": "阿尔托莉雅·潘德拉贡", "className": "lancer"},
    {"collectionNo": SABER, "nameCN": "阿尔托莉雅·潘德拉贡", "className": "saber"},
    {"collectionNo": LANCER_ALTER, "nameCN": "阿尔托莉雅·潘德拉贡〔Alter〕", "className": "lancer"},
    {"collectionNo": ISHTAR_ARCHER, "nameCN": "伊什塔尔", "className": "archer"},
    {"collectionNo": ISHTAR_RIDER, "nameCN": "伊什塔尔", "className": "rider"},
    {"collectionNo": U_OLGA_MARIE, "nameCN": "U－奥尔加玛丽", "className": "unBeastOlgaMarie"},
]


@pytest.fixture
def read_page(cv_session):
    cv_session.ocr_service.set_server("CN")
    cv_session.catalogs.servant_catalog_cache = CATALOG

    def read(name, servant_id=OBERON, *, shift_up=0):
        path = CAPTURES / name
        image = cv2.imread(str(path if path.suffix else path.with_suffix(".jpg")))
        if shift_up:
            # Move the details panel while keeping the servant title fixed.
            image[300:-shift_up] = image[300 + shift_up :].copy()
        return bond_limit._read_bond_limit_page(cv_session.catalogs, cv_session.ocr_service, image, servant_id)

    return read


@pytest.mark.parametrize(
    ("name", "level", "cap"), [("cn_detail_growing", 12, 13), ("cn_detail_growing_10_11.png", 10, 11)]
)
def test_detail_below_the_cap_has_no_release_button(read_page, name, level, cap):
    page = read_page(name)
    assert (page["page"], page["level"], page["cap"]) == ("detail", level, cap)
    assert page["servantMatched"] and page["button"] is None


@pytest.mark.parametrize("shift_up", [0, 48])
def test_detail_at_level_120_has_no_button_at_all(read_page, shift_up):
    page = read_page("cn_detail_level_120", ISHTAR_ARCHER, shift_up=shift_up)
    assert (page["page"], page["level"], page["cap"]) == ("detail", 10, 11)
    assert page["servantMatched"] and page["button"] is None
    assert not read_page("cn_detail_level_120", ISHTAR_RIDER)["servantMatched"]


def test_detail_at_level_120_of_an_unbeast_has_no_button(read_page):
    # The capture from issue #301; the title reads 越兽, a class of its own.
    page = read_page("cn_detail_level_120_unbeast.png", U_OLGA_MARIE)
    assert (page["page"], page["level"], page["cap"]) == ("detail", 12, 13)
    assert page["servantMatched"] and page["button"] is None
    assert not read_page("cn_detail_level_120_unbeast.png", OBERON)["servantMatched"]


def test_detail_at_the_cap_waits_for_the_release_button(read_page, monkeypatch):
    read_lines = bond_limit._read_lines

    def without_button(ocr_service, img, regions):
        lines = read_lines(ocr_service, img, regions)
        button_x = bond_limit.DETAIL_BUTTON_REGION["x"]
        return ["" if region["x"] == button_x else line for region, line in zip(regions, lines)]

    monkeypatch.setattr(bond_limit, "_read_lines", without_button)
    assert read_page("cn_detail_at_cap", LANCER) == {"page": "other"}


def test_mash_detail_with_only_servant_enhancement_has_no_release_button(read_page):
    page = read_page("cn_detail_mash_12_13.png", MASH)
    assert page["page"] == "detail"
    assert page["servantMatched"]
    assert (page["level"], page["cap"]) == (12, 13)
    assert page["button"] is None


@pytest.mark.parametrize("shift_up", [0, 48])
def test_detail_at_the_cap_offers_the_release_button(read_page, shift_up):
    page = read_page("cn_detail_at_cap", LANCER, shift_up=shift_up)
    assert (page["page"], page["level"], page["cap"]) == ("detail", 10, 10)
    assert page["servantMatched"]
    assert page["button"]["x"] == pytest.approx(1709 / 1920, abs=0.02)
    assert page["button"]["y"] == pytest.approx((952 - shift_up) / 1080, abs=0.02)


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


@pytest.fixture
def read_columns(cv_session):
    cv_session.ocr_service.set_server("CN")
    cv_session.store.load_templates(CN_TEMPLATES)

    def read(image, columns=(0, 1, 2, 3, 4), overlay=False):
        return bond_limit._read_bond_columns(
            cv_session.ocr_service, cv_session.store, image, list(columns), overlay
        )["columns"]

    return read


def test_bond_columns_separate_capped_servants_from_growing_ones(read_columns):
    image = cv2.imread(str(CAPTURES / "cn_bond_columns.jpg"))
    columns = read_columns(image, [0, 1, 2, 3, 4, 5])
    assert [c["state"] for c in columns] == ["gaining", "gaining", "gaining", "gaining", "max", None]
    unread = {"state": None, "leveledUp": False, "aboveBaseCap": False}
    assert columns[5] == unread
    assert read_columns(image * 0, [0]) == [unread]


def test_bond_columns_show_who_leveled_up_once_the_totals_settle(read_columns):
    def read(name):
        return read_columns(cv2.imread(str(CAPTURES / f"{name}.jpg")))

    settled = read("cn_bond_columns_level_up")
    assert [c["state"] for c in settled] == ["gaining"] * 5
    assert [c["leveledUp"] for c in settled] == [False, False, True, False, False]
    assert [c["aboveBaseCap"] for c in settled] == [True, True, False, False, True]
    # The same page a second earlier: nothing tells yet who ends at the cap.
    counting = read("cn_bond_columns_counting")
    assert [c["state"] for c in counting] == [None] * 5
    assert not any(c["leveledUp"] for c in counting)
    # The icon can lag behind the totals.
    pending = read("cn_bond_columns_icon_pending")
    assert [c["state"] for c in pending] == ["gaining"] * 5
    assert not any(c["aboveBaseCap"] for c in pending)


@pytest.fixture
def watch_columns(cv_session, monkeypatch):
    """Play captures back on a fake clock as ``(shown until, image)`` pairs."""
    cv_session.ocr_service.set_server("CN")
    cv_session.store.load_templates(CN_TEMPLATES)
    now = 0.0

    def sleep(seconds):
        nonlocal now
        now += seconds

    monkeypatch.setattr(bond_limit.time, "monotonic", lambda: now)
    monkeypatch.setattr(bond_limit.time, "sleep", sleep)

    def watch(*frames):
        nonlocal now
        now = 0.0

        def grab():
            return next(image for until, image in frames if now < until)

        columns = bond_limit._watch_bond_columns(cv_session.ocr_service, cv_session.store, grab, [0, 1, 2, 3, 4])
        return columns["columns"], now

    return watch


def test_watched_columns_are_read_before_a_level_up_covers_them(watch_columns):
    counting, settled, pending = (
        cv2.imread(str(CAPTURES / f"cn_bond_columns_{name}.jpg")) for name in ("counting", "level_up", "icon_pending")
    )
    covered = settled * 0
    columns, _ = watch_columns((1.1, counting), (1.5, settled), (60, covered))
    assert [c["state"] for c in columns] == ["gaining"] * 5
    assert [c["leveledUp"] for c in columns] == [False, False, True, False, False]
    assert [c["aboveBaseCap"] for c in columns] == [True, True, False, False, True]
    # Marks may show up on different frames.
    columns, _ = watch_columns((0.1, pending), (60, settled))
    assert [c["aboveBaseCap"] for c in columns] == [True, True, False, False, True]


def test_a_level_up_mark_counts_while_it_still_drops_into_place(read_columns):
    # 10 -> 11 at the cap, with the artwork already covering the first column.
    columns = read_columns(cv2.imread(str(CAPTURES / "cn_bond_columns_level_up_dropping.jpg")))
    assert [c["leveledUp"] for c in columns] == [False, False, False, False, True]
    assert [c["state"] for c in columns[1:]] == ["gaining", "gaining", "gaining", "max"]


def test_watching_columns_gives_up_when_the_totals_never_settle(watch_columns):
    counting = cv2.imread(str(CAPTURES / "cn_bond_columns_counting.jpg"))
    columns, elapsed = watch_columns((60, counting))
    assert [c["state"] for c in columns] == [None] * 5
    assert not any(c["leveledUp"] for c in columns)
    assert elapsed < 3


@pytest.mark.parametrize("width", [1280, 1920, 2560])
@pytest.mark.parametrize("name", ["cn_bond_columns", "cn_bond_columns_level_up", "cn_bond_columns_icon_pending"])
def test_next_totals_mark_the_end_of_the_count(cv_session, name, width):
    cv_session.store.load_templates(CN_TEMPLATES)

    def settled(capture):
        image = cv2.imread(str(CAPTURES / f"{capture}.jpg"))
        image = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_AREA)
        return bond_limit._bond_totals_settled(cv_session.store, image)

    assert settled(name)
    assert not settled("cn_bond_columns_counting")


@pytest.mark.parametrize("width", [1280, 1920, 2560])
@pytest.mark.parametrize(
    ("name", "leveled_up", "above_base_cap"),
    [
        ("cn_bond_level_up.jpg", 4, []),
        ("cn_bond_level_up_1.jpg", 4, []),
        ("cn_bond_level_up_10.jpg", 4, [0, 3]),
        # 9 -> 10 under the original cap, next to two servants above it.
        ("cn_bond_level_up_10_medusa_saber.jpg", 4, [0, 1]),
        ("cn_bond_level_up_11.jpg", 2, [0, 2, 3, 4]),
        ("cn_bond_level_up_2_jalter_santa_lily.png", 3, []),
        ("cn_bond_level_up_6.png", 4, []),
        ("cn_bond_level_up_multi_level.png", 3, []),
    ],
)
def test_marks_behind_the_level_up_overlay_tell_who_leveled_up(
    cv_session, name, leveled_up, above_base_cap, width
):
    cv_session.store.load_templates(CN_TEMPLATES)
    image = cv2.imread(str(SCREENSHOTS / "battle_result" / name))
    image = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_AREA)

    def marked(mark):
        return [
            column
            for column in range(5)
            if bond_limit._mark_score(cv_session.store, image, column, mark, True) >= mark.threshold
        ]

    assert marked(bond_limit.LEVEL_UP_MARK) == [leveled_up]
    assert marked(bond_limit.ABOVE_BASE_CAP_MARK) == above_base_cap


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


@pytest.mark.parametrize(
    ("title", "name", "class_name"),
    [
        ("所多玛之兽／德拉科 兽", "所多玛之兽／德拉科", "beast"),
        ("埃列什基伽勒 兽", "埃列什基伽勒", "beastEresh"),
    ],
)
def test_detail_at_level_120_of_a_beast_has_no_button(read_page, cv_session, monkeypatch, title, name, class_name):
    # The level 120 capture with a Beast's title: the class label is all that marks a page without a button.
    cv_session.catalogs.servant_catalog_cache = [{"collectionNo": 444, "nameCN": name, "className": class_name}]
    fragments = bond_limit._fragments
    monkeypatch.setattr(
        bond_limit,
        "_fragments",
        lambda ocr, img, region: [{"text": title}]
        if region == bond_limit.SERVANT_TITLE_REGION
        else fragments(ocr, img, region),
    )

    page = read_page("cn_detail_level_120", 444)

    assert (page["page"], page["servantMatched"]) == ("detail", True)
