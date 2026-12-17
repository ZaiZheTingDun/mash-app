from mash_cv.core.session import CvSession
from mash_cv.quests.interlude_quests import (
    _find_interlude_dialogue_choices,
    _find_interlude_quest_rows,
)
from mash_cv.quests.rows import _find_rank_up_quest_rows


def find_rank_up_quest_rows(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {
            "rows": [],
            "diagnostics": {"rankUpAnchorCount": 0, "costAnchorCount": 0, "pairedRowCount": 0},
            "error": err,
        }
    return _find_rank_up_quest_rows(session.settings, session.store, img)


def find_interlude_quest_rows(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {
            "rows": [],
            "diagnostics": {
                "normalAnchorCount": 0,
                "quickLinkAnchorCount": 0,
                "freeQuestAnchorCount": 0,
                "pairedRowCount": 0,
            },
            "error": err,
        }
    return _find_interlude_quest_rows(session.store, img)


def find_interlude_dialogue_choices(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"error": err}
    return {"choices": _find_interlude_dialogue_choices(img)}
