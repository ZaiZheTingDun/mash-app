"""Only item-specific controls can advance an AP recovery step."""

import cv2
import pytest

from mash_cv.commands.ap_recovery import probe_ap_recovery

from ..paths import DATA_DIR, SCREENSHOTS, SERVERS


def ap_request(server):
    labels = [["items/label_item", 1920 if server == "tw" else None]]
    if server == "cn":
        labels.append(["items/label_item_new", 1920])
    return {
        "cmd": "probe_ap_recovery",
        "itemsRegion": {"x": .244, "y": .142, "w": .095, "h": .659},
        "itemThreshold": .82,
        "labelProbes": labels,
        "items": {
            "rainbow": "items/item_saint_quartz",
            "gold": "items/item_apple_gold",
            "silver": "items/item_apple_silver",
            "bronze": "items/item_apple_bronzed_cobalt",
            "copper": "items/item_apple_bronze",
        },
    }


@pytest.fixture
def probe(cv_session, monkeypatch):
    def run(server, path, size=(1920, 1080), obscure=None):
        cv_session.store.load_templates(str(SERVERS / "shared/templates"), key_prefix="shared")
        cv_session.store.load_templates(str(SERVERS / server / "templates"), append=True)
        cv_session.settings.load_config(str(SERVERS / "shared/cv.json"))
        cv_session.settings.load_config(str(SERVERS / server / "cv.json"), merge=True)
        image = cv2.resize(cv2.imread(str(path)), size, interpolation=cv2.INTER_AREA)
        if obscure:
            x1, y1, x2, y2 = obscure
            image[y1:y2, x1:x2] = 0
        monkeypatch.setattr(cv_session.frames, "load_frame", lambda _: (image, None))
        return probe_ap_recovery(cv_session, {**ap_request(server), "checkExit": True})

    return run


@pytest.mark.parametrize("size", [(1280, 720), (1600, 896), (1920, 1080)])
@pytest.mark.parametrize("server,filename,page,enabled", [
    ("cn", "cn_new_item_label.png", "top", (True, True, True)),
    ("cn", "cn_enabled_row.png", "bottom", (True, True, True)),
    ("jp", "jp_disabled_row.png", "bottom", (True, False, True)),
    ("tw", "ap_recovery.jpg", "top", (True, False, False)),
])
def test_ap_rows_share_one_page_and_distinguish_depleted_items(probe, server, filename, page, enabled, size):
    directory = DATA_DIR / "tw" if server == "tw" else SCREENSHOTS / "ap_recovery"
    result = probe(server, directory / filename, size)
    assert result["view"] == "list"
    assert result["page"] == page
    assert "screen" not in result
    items = ["rainbow", "gold", "silver"] if page == "top" else ["silver", "bronze", "copper"]
    assert [row["item"] for row in result["rows"]] == items
    assert tuple(row["enabled"] for row in result["rows"]) == enabled
    for index, row in enumerate(result["rows"]):
        y = (.242 if page == "top" else .275) + .205 * index
        assert row["x"] == pytest.approx(.292, abs=.005)
        assert row["y"] == pytest.approx(y, abs=.012)


@pytest.mark.parametrize("size", [(1280, 720), (1600, 896), (1920, 1080)])
@pytest.mark.parametrize("server,item,quantity", [
    ("cn", "gold", 1), ("cn", "rainbow", 1), ("cn", "silver", 1),
    ("cn", "bronze", 1), ("cn", "copper", 2),
    ("jp", "gold", 1), ("jp", "rainbow", 1), ("jp", "silver", 1),
])
def test_ap_dialog_has_item_specific_evidence_and_no_background_screen(probe, server, item, quantity, size):
    name = "saint_quartz" if item == "rainbow" else item
    result = probe(server, SCREENSHOTS / f"ap_recovery/{server}_{name}_dialog.png", size)
    assert result == {
        "frame": {"source": "image"}, "view": "dialog",
        "item": item, "quantity": quantity, "ready": True,
    }


@pytest.mark.parametrize("obscure", [
    (367, 420, 465, 489),   # minimum beside the slider
    (1090, 519, 1170, 580), # actual consumption in the sentence
    (620, 438, 643, 461),   # slider thumb
])
def test_quantity_is_unknown_if_either_read_or_minimum_position_is_missing(probe, obscure):
    result = probe("cn", SCREENSHOTS / "ap_recovery/cn_copper_dialog.png", obscure=obscure)
    assert result["view"] == "dialog"
    assert result["quantity"] is None
    assert "screen" not in result


def test_a_generic_button_without_the_quartz_warning_cannot_authorize_spending(probe):
    result = probe("cn", SCREENSHOTS / "ap_recovery/cn_saint_quartz_dialog.png",
                   obscure=(490, 620, 1430, 755))
    assert result["view"] == "obscured"
    assert "screen" not in result


@pytest.mark.parametrize("server,path,screen", [
    ("cn", "team/cn_confirm_olga.png", "TeamConfirm"),
    ("jp", "support/jp_select.png", "SupportSelect"),
])
def test_only_exited_dialog_yields_a_destination(probe, server, path, screen):
    result = probe(server, SCREENSHOTS / path)
    assert result["view"] == "unknown"
    assert result["screen"] == screen
