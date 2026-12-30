#!/usr/bin/env python3
"""Writes the licences of everything shipped inside the app to src-tauri/resources/licenses/THIRD_PARTY.txt."""
import collections
import json
import pathlib
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "src-tauri/resources/licenses/THIRD_PARTY.txt"
INTRO = """Twenty Recap includes the software and models below.

Speech recognition: tinyasr (https://github.com/dkaraush/tinyasr) and its models, Apache License 2.0.
The models for Vietnamese (vi) and for English, Spanish, Italian, Portuguese (en-es-it-pt) come with the app; the ones for
other languages are downloaded when you choose such a language, under the same licence.
They were trained primarily on YODAS v3 (https://huggingface.co/datasets/espnet/yodas3) by ESPnet, CC BY 3.0,
a corpus of Creative Commons-licensed YouTube audio; the dataset card names the sources.
Voice detection: Silero VAD (https://github.com/snakers4/silero-vad), MIT License, Copyright (c) 2020-present Silero Team.
Typeface: Archivo, SIL Open Font License 1.1.
"""

texts = collections.defaultdict(set)
missing = []


def add(name, folder, declared):
    names = ("LICEN", "COPYING", "NOTICE", "UNLICENSE", "OFL")
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.upper().startswith(names)]
    for file in files:
        texts[file.read_text(errors="replace").strip()].add(name)
    if not files:
        missing.append(f"{name}: {declared}")


crates = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked"], cwd=ROOT / "src-tauri", stderr=subprocess.DEVNULL))
for crate in crates["packages"]:
    if crate["id"] not in crates["workspace_members"]:
        add(f"{crate['name']} {crate['version']}", pathlib.Path(crate["manifest_path"]).parent, crate["license"])
packages = json.loads(subprocess.check_output(["pnpm", "licenses", "list", "--prod", "--json"], cwd=ROOT))
for licence, group in packages.items():
    for package in group:
        for path in package["paths"]:
            add(package["name"], pathlib.Path(path), licence)
add("Archivo", ROOT / "src/assets/fonts", "OFL-1.1")

OUT.parent.mkdir(parents=True, exist_ok=True)
with OUT.open("w") as out:
    out.write(INTRO + "\nPackages that name their licence without shipping its text:\n")
    out.writelines(f"  {line}\n" for line in sorted(set(missing)))
    for text, names in sorted(texts.items(), key=lambda item: sorted(item[1])):
        out.write(f"\n{'=' * 80}\n{', '.join(sorted(names))}\n{'-' * 80}\n{text}\n")
print(OUT, OUT.stat().st_size)
