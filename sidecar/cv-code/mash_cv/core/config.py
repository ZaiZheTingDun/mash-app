import json


def _deep_merge_dict(base: dict, override: dict) -> dict:
    merged = dict(base)
    for key, value in override.items():
        existing = merged.get(key)
        if isinstance(existing, dict) and isinstance(value, dict):
            merged[key] = _deep_merge_dict(existing, value)
        else:
            merged[key] = value
    return merged


class ScreenConfig:
    def __init__(self) -> None:
        self.config: dict = {"screens": {}}

    def load_config(self, path: str, merge: bool = False) -> dict:
        try:
            with open(path, "r", encoding="utf-8") as f:
                loaded = json.load(f)
        except Exception as exc:
            return {"ok": False, "error": f"failed to load config: {exc}"}
        if merge:
            self.config = _deep_merge_dict(self.config, loaded)
        else:
            self.config = loaded
        screens = len(self.config.get("screens", {}))
        response = {"ok": True, "screens": screens}
        if merge:
            response["merge"] = True
        return response
