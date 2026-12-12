import json
import sys

from mash_cv.core.session import CvSession
from mash_cv.core.templates import TemplateLoadError
from mash_cv.protocol.dispatch import dispatch
from mash_cv.protocol.responses import _reply


def _stream_retry_allowed(req_id) -> bool:
    # Rust holds the transport lock and answers this continuation before any
    # other request can reach the REPL.
    _reply(req_id, {"retryReady": True})
    try:
        decision = json.loads(sys.stdin.readline())
    except json.JSONDecodeError:
        return False
    return isinstance(decision, dict) and decision.get("id") == req_id and decision.get("retry") is True


def _main_repl(session: CvSession) -> None:
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            cmd = json.loads(line)
        except json.JSONDecodeError as exc:
            _reply(None, {"error": f"invalid JSON: {exc}"})
            continue
        if cmd.get("cmd") == "quit":
            break
        try:
            response = dispatch(session, cmd, _stream_retry_allowed)
        except TemplateLoadError as exc:
            response = exc.response
        _reply(cmd.get("id"), response)
