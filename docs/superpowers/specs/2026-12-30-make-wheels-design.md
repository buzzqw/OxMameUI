# Wheel logos from the command line

**Why:** arcade mode shows a logo for each game, but few games have one. Make
them from what the user already has, without the network or other programs.

**Goal:** `oxmameui --make-wheels [SET...]`, built like `--make-videos`.

- No names: every ready game that the library shows. Names: just those sets.
- Source: the title screen (folder or zip). If its background is one flat
  colour, cut the logo out; drop scores, credits and copyright lines.
- When in doubt, draw the game's title with a gradient and an outline.
- Result: transparent PNG, 400 pixels wide, `<set>.png` in the wheel folder.
- A wheel that OxMameUI did not make is never replaced, not even with `--force`.
  Ours carry a PNG text mark; `--force` makes those again.
- `--quit-when-done` closes the window. Counts are printed: cut out, drawn, failed.

**Approaches:** cut out only (true logos, many games without); drawn titles only
(uniform, never the real logo); both, cut out first (chosen by the user).

**Rules found by trying 800 title screens:** background is flat if 90% of the
border and 35% of the picture have its colour. Nearby pixels are joined into
blocks; the logo is wide, taller than text, and not much smaller than any other
block. MAME's "no Title Snapshot" picture is not a title.

**Not included:** downloads, a button in the window, logos on drawn backgrounds.
