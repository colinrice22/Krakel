---
name: faceplate-ui
description: Apply Krakel's two hardware faceplates and two-mode spatial UI guardrails.
---

# Krakel faceplates and modes

Brand: jagged, tactile, crisp button-click / vinyl-crackle early-2000s hardware.
Ban: hacker/Matrix, cyberpunk, generic dark SaaS, Spotify clone visuals.

## Modes
- Mode A (default): compact Winamp-style Master Deck stamped `KRAKEL`,
  custom hardware titlebar, recessed LCD/OEL bay (`SOLOIST`/`LOCAL`, track,
  artist, time, bitrate, pixel waveform), dome transport buttons
  (Prev/Play/Next/Stop/Like/Shuf/Rep), hardware volume fader/dial, latched
  bottom mini-drawer for Queue + Krakel Sync job progress.
- Mode B: expanded Full Workbench (Liked Songs, playlist create/edit/reorder,
  unified Spotify + Krakel Sync search, Local Library, word-synced lyrics,
  queue, recently played, sleep timer, settings + faceplate switcher).

## Faceplates (asset-backed 9-slice PNGs + 3-state sprites, zero runtime blur)
1. `olive_poly` — scuffed olive polycarbonate; pale-mint LCD `#B8D4B8` on
   `#1A261A`; silver concave dome buttons with jagged 1px pressed bevel
   inversion; recessed vertical volume fader; smoked inset bays.
2. `aquatic_oel` — frosted pearl-white / ice-aqua acrylic; sunlit caustics and
   corner screws; cobalt/cyan dot-matrix OEL bay with dithered visualizer and
   optional idle aquatic loop; frosted-silver pill/dome buttons with aqua
   backlit active rings; tactile rotary volume dial; deep-teal list bays.

Krakel Desk inherits both faceplates and syncs `FaceplateId` from the daemon.
