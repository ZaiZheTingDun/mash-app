"""Read the requested battle cues from one immutable snapshot."""

import base64

import cv2

from mash_cv.battle.command_spells import probe_command_spell, spell_picker_source
from mash_cv.battle.enemy_target import probe_enemy_target
from mash_cv.battle.probes import (
    _master_panel_open,
    _order_change_confirm_enabled,
    _probe_order_change_selection,
    _probe_skill_use_dialog,
    _selection_sample,
)
from mash_cv.battle.skill_feedback import probe_selection_enabled, probe_skill_icon
from mash_cv.core.geometry import DEFAULT_REGION
from mash_cv.core.session import CvSession
from mash_cv.core.templates import TemplateLoadError
from mash_cv.detection.elements import _find_element, _find_element_by_name


def probe_skill_frame(session: CvSession, cmd: dict) -> dict:
    stream = session.frames.stream
    if cmd.get("imagePath") or stream is None:
        img, err = session.frames.load_frame(cmd)
        if img is None:
            return {"error": err, "frame": None}
        info = {"source": "image"}
    else:
        cursor = stream.frame_cursor()
        if cmd.get("cursorOnly"):
            return {"frame": cursor}
        after = cmd.get("after")
        if after and after["streamId"] == cursor["streamId"]:
            img, info = stream.wait_for_new_snapshot(after["frameId"], 0.1)
        else:
            img, info = stream.get_latest_snapshot()
        if img is None:
            if not stream.is_decoder_alive():
                return {"frame": None, "error": "scrcpy decoder thread stopped (stream is dead)"}
            return {"frame": None}

    result = {"frame": info, "elements": {}}
    names = list(cmd.get("elements", []))
    if cmd.get("commandSpell"):
        names.extend(("command_spell_close_button", "target_picker_title"))
    if cmd.get("excludeSpellTarget"):
        names.append("target_picker_title")
    if cmd.get("enemyTarget"):
        names.extend(("battle_action_menu", "attack_button", "battle_dialog_close_button"))
    for name in dict.fromkeys(names):
        try:
            match = _find_element_by_name(session.ocr_service, session.settings, session.store, img, "Battle", name)
        except TemplateLoadError:
            # An unavailable picker title cannot authorize a target or rule
            # one out. Keep independent dialog and activation cues intact.
            if name != "target_picker_title":
                raise
            continue
        # Unknown elements must never be treated as evidence of disappearance.
        if not match.get("error"):
            result["elements"][name] = match["found"]
    if cmd.get("commandSpell"):
        result["commandSpell"] = probe_command_spell(img, result["elements"], session.ocr_service.current_server)
    if cmd.get("excludeSpellTarget"):
        picker = result["elements"].get("target_picker_title")
        result["spellTarget"] = spell_picker_source(img) if picker is True else None
    if cmd.get("enemyTarget"):
        result["enemyTarget"] = probe_enemy_target(
            img, session.digits, session.store, result["elements"], session.ocr_service.current_server,
        )
    if dialog := cmd.get("dialog"):
        result["dialog"] = _probe_skill_use_dialog(
            session.store, img, dialog["templateKey"], dialog.get("dialogRegion", DEFAULT_REGION),
            float(dialog.get("dialogThreshold", 0.8)), dialog.get("confirmRegion", DEFAULT_REGION),
        )
        if cmd.get("capture"):
            ok, jpeg = cv2.imencode(".jpg", img, [cv2.IMWRITE_JPEG_QUALITY, 85])
            if ok:
                result["jpegB64"] = base64.b64encode(jpeg).decode("ascii")
    if cmd.get("skillIcon") is not None:
        result["skillIcon"] = probe_skill_icon(img, cmd["skillIcon"])
    if cmd.get("masterPanel"):
        result["masterPanel"] = _master_panel_open(img)
    if selection := cmd.get("selection"):
        match = _find_element(session.store, img, selection["templateKey"], selection["region"], 0.8)
        if not match.get("error"):
            result["selection"] = match["found"]
            if match["found"]:
                result["selectionSample"] = _selection_sample(img)
        if "option" in selection:
            result["selectionEnabled"] = probe_selection_enabled(img, selection) if result.get("selection") else None
    if slot := cmd.get("slot"):
        marker = _probe_order_change_selection(img, slot["x"], slot["y"])
        if marker["ok"]:
            result["slot"] = marker
            if front := cmd.get("frontSlot"):
                first = _probe_order_change_selection(img, front["x"], front["y"])
                if first["ok"]:
                    marker["frontSelected"] = first["selected"]
                marker["confirmEnabled"] = _order_change_confirm_enabled(img)
    return result
