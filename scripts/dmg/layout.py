# /// script
# requires-python = ">=3.10"
# dependencies = ["ds-store==1.3.1", "mac-alias==2.2.2"]
# ///
"""Lays out the installer window by writing its .DS_Store, so Finder does not have to be scripted.

usage: uv run --no-project layout.py <mounted volume> <app name>
The positions match scripts/dmg/background.swift.
"""
import pathlib
import sys

from ds_store import DSStore
from mac_alias import Alias

volume = pathlib.Path(sys.argv[1])
app = sys.argv[2]

WIDTH, HEIGHT, TITLE_BAR = 660, 400, 28
ICON_Y = 206

window = {
    "WindowBounds": f"{{{{200, 120}}, {{{WIDTH}, {HEIGHT + TITLE_BAR}}}}}",
    "ShowSidebar": False,
    "ContainerShowSidebar": False,
    "ShowToolbar": False,
    "ShowTabView": False,
    "ShowStatusBar": False,
    "ShowPathbar": False,
    "SidebarWidth": 0,
}
icons = {
    "viewOptionsVersion": 1,
    "backgroundType": 2,
    "backgroundImageAlias": Alias.for_file(str(volume / ".background" / "background.tiff")).to_bytes(),
    "backgroundColorRed": 1.0,
    "backgroundColorGreen": 1.0,
    "backgroundColorBlue": 1.0,
    "arrangeBy": "none",
    "iconSize": 128.0,
    "textSize": 13.0,
    "labelOnBottom": True,
    "showIconPreview": False,
    "showItemInfo": False,
    "gridSpacing": 100.0,
    "gridOffsetX": 0.0,
    "gridOffsetY": 0.0,
}

with DSStore.open(str(volume / ".DS_Store"), "w+") as store:
    store["."]["vSrn"] = ("long", 1)
    store["."]["bwsp"] = window
    store["."]["icvp"] = icons
    store["."]["icvl"] = ("type", b"icnv")
    store[app]["Iloc"] = (170, ICON_Y)
    store["Applications"]["Iloc"] = (490, ICON_Y)
    # Out of sight also for people who have Finder show hidden files.
    for number, name in enumerate((".background", ".VolumeIcon.icns", ".DS_Store", ".fseventsd")):
        store[name]["Iloc"] = (170 + 130 * number, HEIGHT + 300)
