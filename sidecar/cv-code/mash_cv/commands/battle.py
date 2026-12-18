from mash_cv.battle.bond import _read_bond_level_up
from mash_cv.battle.cards import DEFAULT_COMMAND_CARD_SLOTS, _find_command_cards
from mash_cv.battle.noble_phantasms import DEFAULT_NP_CARD_SLOTS, _find_noble_phantasms
from mash_cv.battle.presentation import _load_command_card_frame
from mash_cv.battle.probes import (
    ORDER_CHANGE_SELECTION_POINT_Y,
    _probe_order_change_selection,
)
from mash_cv.battle.scene import _read_battle_scene
from mash_cv.battle.skills import (
    SKILL_SLOT_MIN_FRACTION,
    SKILL_SLOT_WHITE_LUMA,
    _find_skill_slots,
    _find_skill_targets,
)
from mash_cv.core.geometry import DEFAULT_REGION
from mash_cv.core.session import CvSession
from mash_cv.core.templates import TemplateLoadError


def probe_order_change_selection(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"ok": False, "selected": False, "brightCount": 0, "sampleLumas": [], "error": err}
    return _probe_order_change_selection(
        img, float(cmd["slotX"]), float(cmd.get("slotY", ORDER_CHANGE_SELECTION_POINT_Y)), cmd.get("server")
    )


def find_skill_targets(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"error": err}
    return {"targets": _find_skill_targets(img)}


def find_skill_slots(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"slots": [], "candidates": [], "error": err}
    return _find_skill_slots(
        img,
        cmd.get("points") or [],
        cmd.get("region"),
        float(cmd.get("threshold", SKILL_SLOT_WHITE_LUMA)),
        float(cmd.get("minFraction", SKILL_SLOT_MIN_FRACTION)),
    )


def read_battle_scene(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"scene": None, "total": None, "error": err}
    return _read_battle_scene(
        session.digits,
        session.store,
        img,
        cmd.get("region", DEFAULT_REGION),
        debug=bool(cmd.get("debug", False)),
    )


def find_command_cards(session: CvSession, cmd: dict) -> dict:
    regions = cmd.get("cardRegions") or list(DEFAULT_COMMAND_CARD_SLOTS)
    img, err = _load_command_card_frame(session.frames, cmd, regions)
    if img is None:
        return {"cards": [], "error": err}
    return _find_command_cards(
        session.store,
        img,
        regions,
        [int(s) for s in cmd.get("servantIds", []) if s is not None],
        cmd.get("assetsDir"),
        float(cmd.get("faceThreshold", 0.5)),
        bool(cmd.get("includeCriticalChance", True)),
        cmd.get("commandCodes"),
    )


def find_noble_phantasms(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"slots": [], "error": err}
    regions = cmd.get("npRegions")
    if not regions:
        regions = list(DEFAULT_NP_CARD_SLOTS)
    gauge_regions = cmd.get("npGaugeRegions")
    return _find_noble_phantasms(
        session.digits,
        session.store,
        img,
        regions,
        gauge_regions,
        bool(cmd.get("includeDigitModelDebug", False)),
        bool(cmd.get("includeSequenceRecognition", False)),
    )


def read_bond_level_up(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"ok": False, "reason": "frame_unavailable", "error": err}
    return _read_bond_level_up(
        session.catalogs,
        session.ocr_service,
        session.settings,
        session.store,
        img,
        bool(cmd.get("debug", False)),
    )


def verify_team_slots(session: CvSession, cmd: dict) -> dict:
    from mash_cv.team.verification import verify_team_slots as verify_slots

    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"error": err}
    return verify_slots(img, cmd.get("targets", []))


def recognize_owned_grand_ce(session: CvSession, cmd: dict) -> dict:
    from mash_cv.team.owned_grand_ce import EMPTY_SLOT_NAMES
    from mash_cv.team.owned_grand_ce import recognize_owned_grand_ce as recognize_slots

    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"error": err}
    slots = cmd.get("slots")
    empty_templates = None
    if slots is not None:
        empty_templates = []
        for name in EMPTY_SLOT_NAMES:
            try:
                empty_templates.append(session.store.get_template(f"team_grand_ce/{name}"))
            except TemplateLoadError:
                empty_templates.append(None)
    return recognize_slots(
        img,
        slots,
        session.store.get_template("team_grand_ce/title"),
        session.store.get_template("shared/button_dialog"),
        empty_templates,
    )
