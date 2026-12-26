# BGFX and GLSL Configuration

OxMameUI can configure video options that are passed to the external MAME process.
MAME—not OxMameUI—renders the emulated game and applies BGFX chains or GLSL
shaders.

The OxMameUI interface itself is rendered by `eframe`/`egui`. Changing a MAME
BGFX backend does not change the renderer used for the frontend window.

## Current implementation

The active launch path consists of:

- `src/models/game_properties.rs` — video mode and per-game BGFX settings.
- `src/ui/components/game_properties.rs` — controls and command preview.
- `src/ui/components/advanced_mame_settings.rs` — advanced MAME option controls.
- `src/mame/launcher.rs` — converts saved settings into arguments for MAME.

When the selected video mode is BGFX, the launcher can pass:

- `-video bgfx`
- `-bgfx_backend <backend>`
- `-bgfx_screen_chains <chain>`
- `-bgfx_debug`
- `-bgfx_shadow_mask <texture>`
- `-bgfx_lut <texture>`

`Auto` leaves backend selection to MAME. The UI currently offers OpenGL and
Vulkan on Linux, Direct3D/OpenGL/Vulkan on Windows, and Metal/OpenGL on macOS.
This list describes the selection logic in the code; it is not a claim that all
of those operating systems have been tested for release.

For example, a configured launch can be equivalent to:

```bash
mame pacman \
  -video bgfx \
  -bgfx_backend vulkan \
  -bgfx_screen_chains crt-geom
```

The chain name and its assets must be available to the installed MAME build.
OxMameUI does not include MAME or replace MAME's BGFX chain files.

## Setup

1. Install MAME separately and confirm that its build supports the desired video
   option and backend.
2. In OxMameUI, open **Game options** on a game's page, or **Settings → Games**
   for every game, select BGFX as the video mode, then choose a backend supported by the host.
3. Leave the screen chain at its default unless the chain is present in MAME's
   configured BGFX path.
4. Save the settings and launch a game. Per-game settings override the default
   game properties.

Before troubleshooting OxMameUI, test the equivalent command directly in a
terminal. This separates a MAME/backend problem from frontend configuration.

## Troubleshooting

### MAME rejects the backend

- Run `mame -showusage` and inspect the video/BGFX options supported by that
  build.
- Test `-video bgfx` without `-bgfx_backend` so MAME can select a backend.
- On Linux, try `opengl` if `vulkan` is unavailable, or vice versa.

### A BGFX chain is missing or fails to load

- Remove `-bgfx_screen_chains` and confirm that plain BGFX starts.
- Check the chain name and MAME's `bgfx_path` in its configuration.
- Use chain assets distributed for the installed MAME version; arbitrary GLSL
  files are not interchangeable with MAME BGFX chains.

### A custom GLSL shader has no effect

GLSL shaders need the OpenGL video mode and "Use GLSL shaders" in the options of
the game. MAME names a shader by the path that its `.vsh` and `.fsh` files share;
a path without both files is left out of the command.

### Inspecting the generated command

A debug build prints the `Command` used to launch MAME to the terminal:

```bash
cargo run
```

Launch a game from the interface, then inspect the terminal output. OxMameUI does
not currently define a ROM-name command-line argument.

## References

- [MAME BGFX documentation](https://docs.mamedev.org/advanced/bgfx.html)
- [MAME GLSL documentation](https://docs.mamedev.org/advanced/glsl.html)
