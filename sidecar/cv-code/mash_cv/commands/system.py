from mash_cv.core.session import CvSession


def ping(session: CvSession, cmd: dict) -> dict:
    return {"ok": True, "recognitionDiagnosticsVersion": 1}


def configure_recognition_diagnostics(session: CvSession, cmd: dict) -> dict:
    session.diagnostics.reset(int(cmd.get("timeoutCount", 100)))
    return {"ok": True}


def get_recognition_diagnostics(session: CvSession, cmd: dict) -> dict:
    return session.diagnostics.export(session.settings.config, session.store.template_source_path_for_key)


def load_templates(session: CvSession, cmd: dict) -> dict:
    return session.store.load_templates(
        cmd["dir"], bool(cmd.get("append", False)), str(cmd.get("keyPrefix", ""))
    )


def load_config(session: CvSession, cmd: dict) -> dict:
    return session.settings.load_config(cmd["path"], bool(cmd.get("merge", False)))


def set_server(session: CvSession, cmd: dict) -> dict:
    return session.ocr_service.set_server(str(cmd.get("server", "")))


def set_digit_recognition_mode(session: CvSession, cmd: dict) -> dict:
    return session.digits.set_digit_recognition_mode(str(cmd.get("mode", "")))


def set_sequence_recognition_mode(session: CvSession, cmd: dict) -> dict:
    return session.digits.set_sequence_recognition_mode(str(cmd.get("mode", "")))


def release_ocr(session: CvSession, cmd: dict) -> dict:
    return session.ocr_service.release_ocr()
