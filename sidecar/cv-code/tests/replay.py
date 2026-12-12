"""Run identical JSON requests against a source checkout or unpacked code ZIP."""

import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import cv2

if __package__:
    from .paths import CODE_DIR, DATA_DIR, SERVERS
else:  # Running python tests/replay.py from a checkout.
    from paths import CODE_DIR, DATA_DIR, SERVERS

SIZES = [(1280, 720), (1600, 896), (1600, 900), (1600, 904), (1920, 1080), (2560, 1440)]
CASES = {
    "cn": ["screenshots/battle/np/cn_gauge_120_60_90.jpg", "screenshots/battle/cards/cn_command_crit_100.jpg"],
    "jp": ["stream/jp_attack_clear_904.png", "screenshots/battle/cards/jp_command.png"],
    "tw": ["tw/battle_wave_2.jpg", "tw/command_cards.jpg"],
}


def replay(command, folder: Path):
    folder = folder.resolve()
    # An empty source could otherwise import an unrelated package from PYTHONPATH.
    entry = folder / "mash_cv" / "__init__.py"
    if not entry.is_file():
        raise FileNotFoundError(f"Missing replay package: {entry}")

    started = time.perf_counter()
    results = {}
    timings = {}

    with subprocess.Popen(
        command,
        cwd=folder,
        env={**os.environ, "MASH_CV_CODE_DIR": str(folder)},
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
        encoding="utf-8",
    ) as proc:

        def request(name, **args):
            before = time.perf_counter()
            print(json.dumps({"cmd": name, **args}), file=proc.stdin, flush=True)
            result = json.loads(proc.stdout.readline())
            timings.setdefault(name, []).append(round((time.perf_counter() - before) * 1000, 2))
            if "error" in result:
                raise RuntimeError((name, result))
            return result

        results["ping"] = request("ping")
        timings["startup"] = round((time.perf_counter() - started) * 1000, 2)
        for server, paths in CASES.items():
            request("load_templates", dir=str(SERVERS / "shared/templates"), keyPrefix="shared")
            request("load_templates", dir=str(SERVERS / server / "templates"), append=True)
            request("load_config", path=str(SERVERS / "shared/cv.json"))
            request("load_config", path=str(SERVERS / server / "cv.json"), merge=True)
            request("set_server", server=server.upper())
            for index, path in enumerate(paths):
                source = cv2.imread(str(DATA_DIR / path))
                original = source.shape[1], source.shape[0]
                print(path, original, file=sys.stderr)
                for size in SIZES:
                    with tempfile.TemporaryDirectory() as tmp:
                        image = (
                            source
                            if size == original
                            else cv2.resize(source, size, interpolation=cv2.INTER_AREA)
                        )
                        target = str(Path(tmp) / "frame.png")
                        if not cv2.imwrite(target, image):
                            raise OSError(target)
                        key = f"{path}@{size}"
                        results[key] = [request("detect", imagePath=target)]
                        if index:
                            results[key].append(request("find_command_cards", imagePath=target))
                            results[key].append(request("find_noble_phantasms", imagePath=target))
                        else:
                            region = dict(x=0.587, y=0.0, w=0.160, h=0.062)
                            results[key].append(request("read_battle_scene", imagePath=target, region=region))
                            if server == "cn" and size == (1920, 1080):
                                for attempt in range(2):
                                    results[f"ocr-{attempt}"] = request(
                                        "ocr_region", imagePath=target, region=region
                                    )
                                results["release"] = request("release_ocr")
        print('{"cmd":"quit"}', file=proc.stdin, flush=True)
    if proc.returncode:
        raise RuntimeError(proc.returncode)
    print(json.dumps(timings), file=sys.stderr)
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=CODE_DIR)
    parser.add_argument("--runtime", type=Path)
    args = parser.parse_args()
    command = [str(args.runtime)] if args.runtime else [sys.executable, "-m", "mash_cv"]
    print(json.dumps(replay(command, args.source), sort_keys=True, ensure_ascii=False))
