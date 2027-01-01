from mash_cv.commands import (
    battle,
    detection,
    enhancement,
    pinned_support,
    quests,
    stream,
    support,
    system,
)
from mash_cv.core.session import CvSession

HANDLERS = {
    "ping": system.ping,
    "configure_recognition_diagnostics": system.configure_recognition_diagnostics,
    "get_recognition_diagnostics": system.get_recognition_diagnostics,
    "load_templates": system.load_templates,
    "load_config": system.load_config,
    "set_server": system.set_server,
    "set_digit_recognition_mode": system.set_digit_recognition_mode,
    "set_sequence_recognition_mode": system.set_sequence_recognition_mode,
    "start_mumu_stream": stream.start_mumu_stream,
    "mumu_snapshot": stream.mumu_snapshot,
    "touch": stream.send_touch,
    "scrcpy_touch": stream.send_touch,
    "stop_stream": stream.stop_stream,
    "release_ocr": system.release_ocr,
    "get_frame": stream.get_frame,
    "detect": detection.detect,
    "find_element": detection.find_element,
    "find_element_by_name": detection.find_element_by_name,
    "find_rank_up_quest_rows": quests.find_rank_up_quest_rows,
    "find_interlude_rows": quests.find_interlude_rows,
    "read_friend_inventory": detection.read_friend_inventory,
    "read_region_luma": detection.read_region_luma,
    "probe_order_change_selection": battle.probe_order_change_selection,
    "probe_skill_use_dialog": detection.probe_skill_use_dialog,
    "read_battle_scene": battle.read_battle_scene,
    "find_command_cards": battle.find_command_cards,
    "find_noble_phantasms": battle.find_noble_phantasms,
    "find_touko_np": battle.find_touko_np,
    "find_supports": support.find_supports,
    "capture_support_candidates": pinned_support.capture_support_candidates,
    "match_pinned_support": pinned_support.match_pinned_support,
    "compare_pinned_support_assets": pinned_support.compare_pinned_support_assets,
    "ocr_region": detection.ocr_region,
    "read_bond_level_up": battle.read_bond_level_up,
    "read_bond_columns": battle.read_bond_columns,
    "read_bond_limit_page": battle.read_bond_limit_page,
    "read_level_digits": enhancement.read_level_digits,
    "verify_team_slots": battle.verify_team_slots,
    "recognize_owned_grand_ce": battle.recognize_owned_grand_ce,
    "verify_support_ce": support.verify_support_ce,
    "find_region": detection.find_region,
    "find_item_grid": enhancement.read_grid,
    "find_enhancement_servant_grid": enhancement.read_grid,
    "read_craft_essence_grid": enhancement.read_grid,
    "read_craft_essence_main_target": enhancement.read_craft_essence_main_target,
}


def dispatch(session: CvSession, cmd: dict, confirm_retry) -> dict:
    action = cmd.get("cmd")
    # Only stream startup can exchange intermediate messages with the client.
    if action == "start_stream":
        return stream.start_stream(session, cmd, confirm_retry)
    handler = HANDLERS.get(action) if isinstance(action, str) else None
    if handler is None:
        return {"error": f"unknown command: {action}"}
    return handler(session, cmd)
