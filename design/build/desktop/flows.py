"""Prototype links, flow starting points and the Flow overview page of Attic Desktop.

Runs after every screen module.

Prototype
---------
The screen modules record links in the shared Builder (deskkit.builder): the rail's destinations, the player bar
opening Now Playing, a row opening its detail, back and close. `wire` adds them to the Light frames and mirrors
them on the Dark copies: a destination dissolves, a detail screen slides in from the end, an overlay rises from
the bottom, as desktop/DESIGN.md › Motion says. Flow starting points are named after the flows.

Flow overview page
------------------
Cards (screen name, key, area colour stripe) on a grid grouped by area, joined by orthogonal arrows labelled with
what the person does. The drawing is expressive/flows.py's `build_overview`, given desktop's cards and arrows; a
card whose frame is not in the build is left out with its arrows.
"""
from __future__ import annotations

from figbuild.kit import Doc
from expressive import flows as xf

from . import deskkit as dk

AREAS = {   # area -> (Canvas variable, hex, description)
    "first-run": ("flow/first-run", "#7C3AED", "First run and scanning"),
    "tabs": ("flow/tabs", "#0284C7", "Destinations on the rail"),
    "settings": ("flow/settings", "#475569", "Settings"),
    "recap": ("flow/recap", "#DB2777", "Recap"),
    "collections": ("flow/collections", "#059669", "Collections"),
    "player": ("flow/player", "#EA580C", "Now Playing, queue and lyrics"),
    "sheets": ("flow/sheets", "#CA8A04", "Menus and dialogs"),
    "outside": ("flow/outside", "#A1A1AA", "Outside the window"),
}

# key, column, row, area (card colour), caption. Keys are frames of the Screens page (d.screens).
NODES: list[tuple] = [
    ("first_run_welcome_default", 0, 0, "first-run", "Once per install"),
    ("first_run_folders_default", 0, 1, "first-run", None),
    ("first_run_theme_default", 0, 2, "first-run", None),
    ("first_run_scanning_default", 0, 3, "first-run", None),
    ("first_run_found_default", 0, 4, "first-run", None),
    ("empty_no_folders_default", 0, 6, "first-run", "Later launches with no music folder"),
    ("scan_shell_default", 0, 7, "first-run", None),
    ("home_default", 1, 0, "tabs", "Destination · where the app opens"),
    ("home_albums_default", 1, 1, "tabs", "Also Artists and Folders"),
    ("search_default", 1, 3, "tabs", "Destination · ⌘F"),
    ("search_results_default", 1, 4, "tabs", None),
    ("library_default", 1, 6, "tabs", "Destination · list and detail"),
    ("library_playlists_default", 1, 7, "tabs", None),
    ("settings_default", 2, 0, "settings", "Also ⌘, and the app menu"),
    ("interests_default", 3, 0, "settings", None),
    ("licences_default", 3, 1, "settings", None),
    ("equaliser_page_default", 3, 2, "settings", None),
    ("licence_text_default", 4, 1, "settings", None),
    ("recap_default", 2, 3, "recap", None),
    ("recap_story_default", 3, 3, "recap", None),
    ("genre_default", 2, 4, "collections", None),
    ("mood_default", 2, 5, "collections", None),
    ("album_default", 2, 6, "collections", None),
    ("artist_default", 2, 7, "collections", None),
    ("playlist_default", 2, 8, "collections", None),
    ("favourites_default", 2, 9, "collections", None),
    ("song_menu_default", 3, 6, "sheets", "Also the row's more button"),
    ("dialog_add_to_playlist_default", 4, 6, "sheets", None),
    ("dialog_language_default", 4, 7, "sheets", None),
    ("dialog_share_default", 4, 8, "sheets", None),
    ("dialog_new_playlist_default", 5, 6, "sheets", "Also File › New Playlist…, ⌘N"),
    ("playlist_reorder_default", 3, 8, "sheets", None),
    ("dialog_add_songs_default", 3, 9, "sheets", None),
    ("now_playing_up_next_default", 3, 11, "player", "From the player bar on any screen, or ⇧⌘P"),
    ("now_playing_lyrics_default", 3, 12, "player", None),
    ("queue_default", 3, 13, "player", "From the player bar's queue button, or ⇧⌘U"),
    ("now_playing_menu_default", 4, 11, "player", None),
    ("lyrics_synced_default", 4, 12, "player", "Also the player bar's lyrics button, ⇧⌘L"),
    ("equaliser_dialog_default", 5, 11, "sheets", "Also Playback › Equaliser…, ⇧⌘E"),
    ("sleep_timer_default", 5, 12, "sheets", "Also Playback › Sleep Timer…, ⇧⌘T"),
    ("equaliser_save_preset_default", 6, 11, "sheets", None),
    ("mini_player_playing_default", 7, 11, "outside", "Click Attic's item in the menu bar"),
    ("about_window", 7, 12, "outside", "App menu › About Attic"),
]
# Boxes that group the cards on the canvas: title, area colour, (col0, row0, col1, row1)
BANDS: list[tuple] = [
    ("First run and scanning", "first-run", (0, 0, 0, 7)),
    ("Destinations on the rail", "tabs", (1, 0, 1, 7)),
    ("Settings", "settings", (2, 0, 4, 2)),
    ("Recap", "recap", (2, 3, 3, 3)),
    ("Collections", "collections", (2, 4, 2, 9)),
    ("Song menu and dialogs", "sheets", (3, 6, 5, 9)),
    ("Now Playing, queue and lyrics", "player", (3, 11, 6, 13)),
    ("Outside the window", "outside", (7, 11, 7, 12)),
]
# src, dst, action label, back (dashed). An arrow joins cards in neighbouring columns, or a card and the one under it.
EDGES: list[tuple] = [
    ("first_run_welcome_default", "first_run_folders_default", "Get started", False),
    ("first_run_folders_default", "first_run_theme_default", "Continue", False),
    ("first_run_theme_default", "first_run_scanning_default", "Continue", False),
    ("first_run_scanning_default", "first_run_found_default", "Scan finishes", False),
    ("first_run_found_default", "home_default", "Start listening", False),
    ("empty_no_folders_default", "scan_shell_default", "Add music folder", False),
    ("scan_shell_default", "home_default", "Scan finishes", False),
    ("home_default", "home_albums_default", "Click a filter", False),
    ("home_default", "settings_default", "Click the gear", False),
    ("home_default", "recap_default", "Click the Recap card", False),
    ("settings_default", "interests_default", "Moods and interests", False),
    ("settings_default", "licences_default", "Open-source licences", False),
    ("settings_default", "equaliser_page_default", "Equaliser", False),
    ("licences_default", "licence_text_default", "Click a licence", False),
    ("recap_default", "recap_story_default", "Play the story", False),
    ("search_default", "search_results_default", "Type", False),
    ("search_default", "genre_default", "Click a genre", False),
    ("search_default", "mood_default", "Click a mood", False),
    ("search_results_default", "album_default", "Click an album", False),
    ("library_default", "library_playlists_default", "Click Playlists", False),
    ("library_playlists_default", "playlist_default", "Click a playlist", False),
    ("library_playlists_default", "favourites_default", "Click Favourites", False),
    ("album_default", "artist_default", "Click the artist", False),
    ("album_default", "song_menu_default", "Right click a song", False),
    ("song_menu_default", "dialog_add_to_playlist_default", "Add to playlist", False),
    ("song_menu_default", "dialog_language_default", "Language", False),
    ("song_menu_default", "dialog_share_default", "Share", False),
    ("dialog_add_to_playlist_default", "dialog_new_playlist_default", "New playlist", False),
    ("playlist_default", "playlist_reorder_default", "Reorder songs", False),
    ("playlist_default", "dialog_add_songs_default", "Add songs", False),
    ("now_playing_up_next_default", "now_playing_lyrics_default", "Click Lyrics", False),
    ("now_playing_up_next_default", "now_playing_menu_default", "Click the menu button", False),
    ("now_playing_lyrics_default", "lyrics_synced_default", "Open full window", False),
    ("now_playing_menu_default", "equaliser_dialog_default", "Equaliser", False),
    ("now_playing_menu_default", "sleep_timer_default", "Sleep timer", False),
    ("equaliser_dialog_default", "equaliser_save_preset_default", "Save as preset", False),
]
# flow starting points: (frame key, flow name)
FLOWS: list[tuple] = [
    ("first_run_welcome_default", "First run"), ("home_default", "Browse and play"), ("search_default", "Search"),
    ("library_default", "Library"), ("album_default", "Play an album"), ("settings_default", "Settings"),
    ("recap_default", "Recap"), ("now_playing_up_next_default", "Now Playing"),
]

INTRO = ("How a person moves through Attic on a desktop, from the first run to the deepest dialog. Each card is a frame "
         "on the Screens page (its name and key); the stripe is its area. Arrows are labelled with what the person "
         "does: solid ones go forward, dashed ones go back. The rail switches between the three destinations from any "
         "screen, and the player bar opens Now Playing from any screen; those arrows are left out. Every arrow also "
         "has a shortcut or a menu item, which desktop/DESIGN.md lists.")


def wire(d: Doc, ctx: dict) -> int:
    B = dk.builder(d, ctx)
    n = 0
    for src, layer, dst, kind in B.links:
        if src not in d.screens or (dst and dst not in d.screens):
            continue
        try:
            if kind == "tab":
                d.link(src, layer, dst, transition="dissolve", duration=200)
            elif kind == "open":
                d.link(src, layer, dst, transition="moveIn", direction="top", duration=400)
            elif kind == "push":
                d.link(src, layer, dst, transition="slideIn", direction="left", duration=400)
            else:
                d.link(src, layer, None, action="back")
            n += 1
        except Exception as e:                  # a layer a later edit of its frame removed
            print(f"    link {src} -> {dst}: {str(e)[:120]}", flush=True)
    starts = 0
    for key, name in FLOWS:
        if key in d.screens:
            d.flow_start(key, name)
            starts += 1
    print(f"    prototype: {n} links, {starts} flow starts", flush=True)
    return n


def build_overview(d: Doc, ctx: dict):
    saved = (xf.AREAS, xf.NODES, xf.BANDS, xf.EDGES)
    xf.AREAS, xf.NODES, xf.EDGES = AREAS, NODES, EDGES
    present = {n[0] for n in NODES if n[0] in d.screens}
    xf.BANDS = [b for b in BANDS if any(b[2][0] <= c <= b[2][2] and b[2][1] <= r <= b[2][3]
                                        for k, c, r, _, _ in NODES if k in present)]
    try:
        if present:
            xf.build_overview(d, ctx)
            page = d.pages["Flow overview"]
            for n in d.get(page, depth=1).get("children", []):
                if n.get("name") == "Intro":
                    d.set(n["id"], characters=INTRO)
    finally:
        xf.AREAS, xf.NODES, xf.BANDS, xf.EDGES = saved


def hygiene(d: Doc, ctx: dict):
    """Default-named layers on the pages this package draws; every count should be 0."""
    from figbuild import tabletkit as tk
    roots = {n: d.pages[n] for n in ("Screens", dk.COMPONENTS_PAGE) if n in d.pages}
    report = tk.hygiene(d, roots)
    ctx["hygiene"] = report
    for label, bad in report.items():
        print(f"    hygiene {label}: {len(bad)} default-named layers {bad[:8]}", flush=True)


def build(d: Doc, ctx: dict):
    wire(d, ctx)
    build_overview(d, ctx)
    hygiene(d, ctx)
