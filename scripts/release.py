# /// script
# requires-python = ">=3.11"
# dependencies = ["cryptography==46.0.3"]
# ///
"""Gathers the files of a release, checks them and prints the commands that publish it. Publishes nothing itself.

usage: uv run --no-project scripts/release.py <notes.en.md> <notes.vi.md>

Run scripts/build-mac.sh and scripts/build-windows.sh first, with the same CARGO_TARGET_DIR. The notes say in a few
lines what is new; the app shows them before it updates itself.
"""
import base64
import hashlib
import json
import os
import pathlib
import plistlib
import re
import shlex
import shutil
import subprocess
import sys
import tarfile
import tempfile
from datetime import datetime, timezone

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

ROOT = pathlib.Path(__file__).resolve().parent.parent
REPO = "tai9/twenty-recap"
APP = "Twenty Recap.app"
TEAM = "HT65UZB4NU"


def fail(message):
    sys.exit(f"error: {message}")


def one_version():
    cargo = re.search(r'\[workspace\.package\]\s*version = "([^"]+)"', (ROOT / "src-tauri/Cargo.toml").read_text())
    versions = {
        "package.json": json.loads((ROOT / "package.json").read_text())["version"],
        "tauri.conf.json": json.loads((ROOT / "src-tauri/tauri.conf.json").read_text())["version"],
        "Cargo.toml": cargo and cargo[1],
    }
    if len(set(versions.values())) != 1:
        fail(f"the versions differ: {versions}")
    return versions["package.json"]


def public_key():
    """The key inside the app."""
    key = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text())["plugins"]["updater"]["pubkey"]
    return base64.b64decode(base64.b64decode(key).decode().splitlines()[1])


def check_update(file, signature, key, version):
    """The checks of the app itself (minisign), so that a wrong key is found here and not by everyone's app."""
    _, line, comment, comment_line = base64.b64decode(signature).decode().splitlines()[:4]
    signed = base64.b64decode(line)
    comment = comment.removeprefix("trusted comment: ")
    try:
        if signed[:2] != b"ED" or signed[2:10] != key[2:10]:
            raise InvalidSignature
        public = Ed25519PublicKey.from_public_bytes(key[10:])
        public.verify(signed[10:], hashlib.blake2b(file.read_bytes()).digest())
        public.verify(base64.b64decode(comment_line), signed[10:] + comment.encode())
    except InvalidSignature:
        fail(f"{file.name}: the app would refuse this signature")
    if f"version:{version}" not in comment.split("\t"):
        fail(f"{file.name}: signed for another version ({comment})")


def check_source(program, name):
    """A test build asks another server, or trusts another key."""
    updater = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text())["plugins"]["updater"]
    if not all(text.encode() in program for text in [updater["pubkey"], *updater["endpoints"]]):
        fail(f"the {name} app does not get its updates from {updater['endpoints'][0]}")


def check_mac(archive, version):
    with tarfile.open(archive) as tar:
        info = plistlib.load(tar.extractfile(f"{APP}/Contents/Info.plist"))
        check_source(tar.extractfile(f"{APP}/Contents/MacOS/twenty-recap").read(), "Mac")
    if info["CFBundleShortVersionString"] != version:
        fail(f"the Mac app is version {info['CFBundleShortVersionString']}, not {version}")
    # Unpacked as every app will: Apple's ticket has to be inside, and the permissions people gave hang on the team.
    with tempfile.TemporaryDirectory() as folder:
        subprocess.run(["tar", "-xzf", archive, "-C", folder], check=True)
        app = pathlib.Path(folder) / APP
        requirement = f'=identifier "com.twentylabs.recap" and anchor apple generic and certificate leaf[subject.OU] = {TEAM}'
        if subprocess.run(["codesign", "--verify", "--deep", "--strict", f"-R{requirement}", app]).returncode:
            fail("the Mac app is not signed with our Developer ID")
        if subprocess.run(["xcrun", "stapler", "validate", "-q", app]).returncode:
            fail("the Mac app is not notarized")


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    notes, notes_vi = (pathlib.Path(path).read_text().strip() for path in sys.argv[1:])
    if not notes or not notes_vi:
        fail("the notes are empty")

    version = one_version()
    target = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "src-tauri/target")).resolve()
    mac = target / "release/bundle"
    setup = target / f"x86_64-pc-windows-msvc/release/bundle/nsis/Twenty Recap_{version}_x64-setup.exe"
    files = {
        "TwentyRecap.dmg": mac / "dmg/TwentyRecap.dmg",
        "TwentyRecap-Setup.exe": setup,
        "TwentyRecap.app.tar.gz": mac / "macos/TwentyRecap.app.tar.gz",
    }
    updates = {"darwin-aarch64": "TwentyRecap.app.tar.gz", "windows-x86_64": "TwentyRecap-Setup.exe"}
    signatures = {name: files[name].with_name(files[name].name + ".sig") for name in updates.values()}
    if missing := [str(file) for file in [*files.values(), *signatures.values()] if not file.is_file()]:
        fail("build these first:\n  " + "\n  ".join(missing))

    key = public_key()
    for name, signature in signatures.items():
        check_update(files[name], signature.read_text(), key, version)
    check_mac(files["TwentyRecap.app.tar.gz"], version)
    check_source((target / "x86_64-pc-windows-msvc/release/twenty-recap.exe").read_bytes(), "Windows")

    out = target / f"release-{version}"
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir()
    for name, file in files.items():
        shutil.copyfile(file, out / name)
    tag = f"v{version}"
    (out / "latest.json").write_text(json.dumps({
        "version": version,
        "notes": notes,
        "notes_vi": notes_vi,
        "pub_date": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": {
            platform: {
                "signature": signatures[name].read_text().strip(),
                "url": f"https://github.com/{REPO}/releases/download/{tag}/{name}",
            } for platform, name in updates.items()
        },
    }, indent=2, ensure_ascii=False) + "\n")

    names = [*files, "latest.json"]
    sums = "\n".join(f"{hashlib.sha256((out / name).read_bytes()).hexdigest()}  {name}" for name in names)
    body = out / "notes.md"
    body.write_text(f"{notes}\n\n### SHA-256\n```\n{sums}\n```\n")
    print(sums)

    quote = lambda *words: " ".join(shlex.quote(str(word)) for word in words)
    print(f"""
1. Make a draft. Nobody sees it, and no app is told about it.
{quote("gh", "release", "create", tag, "--repo", REPO, "--draft", "--target", "main",
       "--title", f"Twenty Recap {version}", "--notes-file", body, *(out / name for name in names))}

2. All {len(names)} files must be listed as "uploaded" here:
{quote("gh", "release", "view", tag, "--repo", REPO, "--json", "assets", "--jq", '.assets[] | "\\(.state) \\(.name)"')}

3. Publish. From this moment every app offers the update.
{quote("gh", "release", "edit", tag, "--repo", REPO, "--draft=false", "--latest")}

4. This must print {version}:
curl -fsSL https://github.com/{REPO}/releases/latest/download/latest.json | jq -r .version""")


main()
