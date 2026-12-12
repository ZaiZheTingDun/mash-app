import json
import os
import sys
from typing import Optional


def _servants_json_path() -> Optional[str]:
    env_path = os.environ.get("MASH_CV_SERVANTS_JSON_PATH")
    if env_path and os.path.isfile(env_path):
        return env_path
    return None


class ServantCatalog:
    def __init__(self) -> None:
        self.servant_catalog_cache: Optional[list[dict]] = None

    def load_servant_catalog(self) -> list[dict]:
        if self.servant_catalog_cache is not None:
            return self.servant_catalog_cache
        path = _servants_json_path()
        if not path:
            self.servant_catalog_cache = []
            return self.servant_catalog_cache
        try:
            with open(path, "r", encoding="utf-8") as f:
                loaded = json.load(f)
        except Exception as exc:  # noqa: BLE001
            print(f"[mash-cv] failed to load servants.json: {exc}", file=sys.stderr)
            self.servant_catalog_cache = []
            return self.servant_catalog_cache
        self.servant_catalog_cache = loaded if isinstance(loaded, list) else []
        return self.servant_catalog_cache
