import cv2

from mash_cv.battle.bond import _read_bond_level_up
from mash_cv.battle.cards import DEFAULT_COMMAND_CARD_SLOTS, _find_command_cards
from mash_cv.battle.noble_phantasms import DEFAULT_NP_CARD_SLOTS, _find_noble_phantasms
from mash_cv.battle.predictions import _read_turn_count_model_label
from mash_cv.battle.presentation import _load_command_card_frame
from mash_cv.battle.probes import (
    ORDER_CHANGE_SELECTION_POINT_Y,
    _probe_order_change_selection,
)
from mash_cv.battle.scene import _read_battle_scene
from mash_cv.battle.selection import observe_selection
from mash_cv.core.geometry import DEFAULT_REGION
from mash_cv.core.session import CvSession
from mash_cv.core.templates import TemplateLoadError
from mash_cv.detection.elements import _find_element_by_name
from mash_cv.detection.screen import _detect_screen


def probe_order_change_selection(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"ok": False, "selected": False, "brightCount": 0, "sampleLumas": [], "error": err}
    return _probe_order_change_selection(
        img, float(cmd["slotX"]), float(cmd.get("slotY", ORDER_CHANGE_SELECTION_POINT_Y)), cmd.get("server")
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


def probe_attack_frame(session: CvSession, cmd: dict) -> dict:
    """Collect all controls on the same frame and return its stream cursor."""
    stream = session.frames.stream
    if cmd.get("imagePath") or stream is None:
        img, err = session.frames.load_frame(cmd)
        if img is None:
            return {"frame": None, "error": err}
        info = None
    else:
        cursor = stream.frame_cursor()
        after = cmd.get("after")
        if after and cursor and cursor["streamId"] == after["streamId"]:
            img, info = stream.wait_for_new_snapshot(after["frameId"], .1)
        else:
            img, info = stream.get_latest_snapshot()
        if img is None:
            if not stream.is_decoder_alive():
                return {"frame": None, "error": "scrcpy decoder thread stopped (stream is dead)"}
            return {"frame": None}

    def control(screen: str, element: str) -> bool | None:
        found = _find_element_by_name(
            session.ocr_service, session.settings, session.store, img, screen, element
        )
        return None if found.get("error") else found["found"]

    close = control("Attack", "cannot_use_np_close_button")
    # The shared Attack rule matches the return arrow. Reuse its exact crop,
    # scale and threshold on this frame, including when a dialog covers the hand.
    attack = _detect_screen(session.settings, session.store, img, ["Attack"])
    result = observe_selection(session.store, img, close is True, return_visible=attack["screen"] == "Attack")
    result["frame"] = info
    result["dialog"] = close
    for field, element in (("speedTwo", "battle_speed_2"), ("speedOne", "battle_speed_1")):
        try:
            result[field] = control("Attack", element)
        except TemplateLoadError:
            # Unknown speed must not trigger a toggle or prevent card selection.
            result[field] = None
    if cmd.get("checkBattle"):
        result["menu"] = control("Battle", "battle_action_menu")
        result["attack"] = control("Battle", "attack_button")
        result["battleDialog"] = control("Battle", "battle_dialog_close_button")
    # The right NP can cover TURN on the hand. Read the unobstructed HUD
    # on the very frame that authorizes the Attack tap, without another IPC.
    baseline = result["returnVisible"] and result["upright"] and len(result["badges"]) == 2
    outside_hand = (close is False and not result["returnVisible"] and not result["upright"]
                    and not result["badges"] and not result["playedCards"])
    if cmd.get("exitScreens") and outside_hand:
        result["exitScreen"] = _detect_screen(session.settings, session.store, img, cmd["exitScreens"])["screen"]
    actionable = outside_hand and result.get("menu") and result.get("attack") and result.get("battleDialog") is False
    entry = actionable and not cmd.get("exitScreens")
    if cmd.get("sceneRegion") and (baseline or entry or (actionable and result.get("exitScreen") == "Battle")):
        try:
            hud = _read_battle_scene(session.digits, session.store, img, cmd["sceneRegion"])
        except (TemplateLoadError, OSError, ValueError, cv2.error):
            if entry:
                return result
            raise
        if hud.get("errorCode"):
            # A reported shadow-mode mismatch remains a diagnostic failure.
            return {"frame": info, **hud}
        if hud.get("scene") and hud.get("total"):
            result["scene"] = [hud["scene"], hud["total"]]
            try:
                turn = _read_turn_count_model_label(img)
            except (OSError, ValueError, cv2.error):
                # Turn digits are optional. Keep the wave and card evidence.
                return result
            if turn.isdecimal():
                result["turn"] = int(turn)
    return result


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
