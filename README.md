# Remaster Havoc

A new engine for Rayman 3: Hoodlum Havoc, written in Rust. It runs natively
(Vulkan, Metal or DirectX 12 through wgpu) and reads the data files of your
installed copy of the game. **No game data is included**; you need your own copy
(the GOG release works).

This is a long-term project. The engine does not run levels yet. So far it has:

- **The menu**, the app's frame from the start: keyboard and mouse, options
  (fullscreen, vsync, menu size, game folder), saved settings.
- **Game data access**: the CNT archives and GF textures are decoded natively
  (all 4,074 textures in the GOG release decode).
- **Texture viewer and rework workflow**: browse every texture, export any of
  them as PNG, and the engine uses your edited PNGs in place of the originals.

## Building and running

```sh
cargo run --release
```

It looks for the GOG version in the usual Lutris and Wine prefixes. If it
isn't found, set the folder in Options → Game data (the game folder, or the
`Gamedatabin` folder inside it).

Settings are stored in `~/.config/remaster-havoc/settings.toml`.

## Reworking textures

Textures, the interface ones in particular, are meant to be easy to rework.
Each texture can be replaced by a PNG in the rework folder
(`~/.local/share/remaster-havoc/rework` on Linux by default, changeable in
Options → Game data):

```text
rework/
  textures/menu/mnu_opti.png    replaces menu/mnu_opti.gf from tex32_1.cnt / tex32_2.cnt
  textures/texts/typoray3.png   (fonts)
  vignettes/loadingb_01.png     replaces loadingb_01.gf from vignette.cnt (loading screens)
```

The workflow:

1. Open **Textures**. The **Interface** group lists the menu, font and
   loading-screen textures.
2. Use **Export … for rework** (whole folder) or **Export for rework** (one
   texture). It writes the original as PNG into the rework folder. Existing
   files are never overwritten.
3. Edit the PNG in any image editor. Higher resolutions are fine; keep the
   aspect ratio.
4. Save it. The viewer picks up the change within a second and marks the
   texture **reworked**, and **Reworked / Original** compares the two.

The two tex32 archives share one namespace, as in the game, so one PNG
replaces a texture wherever it is used. Delete a PNG to return to the
original.

The app's own menu draws its shapes in code, with colours and fonts in
`crates/remaster-havoc/src/ui/theme.rs` and font files in
`crates/remaster-havoc/assets/fonts`.

## Layout

| Crate | What it does |
| --- | --- |
| `crates/r3-data` | Reads the game's files: CNT archives, GF textures, finding the install. No graphics dependencies. |
| `crates/remaster-havoc` | The application: window, GPU, menu, texture viewer, rework folder. |

Developer options:

- `--page home|textures|options|data` opens a page directly.
- `--select menu` or `--select menu/mnu_opti.gf` selects a folder or texture.
- `--screenshot out.bmp [--wait 2]` saves the app's own frame after the given
  number of seconds, then quits.
- `cargo run -p r3-data --example cnt_list -- <file.cnt> [folder…]` lists an
  archive.

Tests: `cargo test`. The tests that read the installed game are skipped when no
install is found; `R3_DATA=<folder>` points them at one.

## File formats

### CNT archives (`tex32_1.cnt`, `tex32_2.cnt`, `vignette.cnt`, …)

All values are little endian.

```text
i32 directory count, i32 file count, u8 is_xor, u8 has_checksum, u8 xor_key
directories: i32 length, name (each byte XOR xor_key when is_xor)
u8 checksum (if has_checksum)
files: i32 directory index (-1 = root), i32 length, name (XOR as above),
       [u8; 4] file key, u32 checksum, u32 offset, u32 size
```

File data byte `i` is XOR'd with `file_key[i % 4]`.

### GF textures

```text
u32 format, i32 width, i32 height, u8 channels, u8 mip levels (0 = 1), u8 run marker
```

The pixel data is one run-length encoded stream: the marker byte is followed
by a value and a count; any other byte is a literal. Decoded, it holds one
plane per channel, each with all mip levels largest first. The 8-bit formats
store planes as B, G, R(, A); the 16-bit formats (565 and 4444 in the `tex16`
archives) store a low-byte plane and a high-byte plane. Rows are stored
bottom-up, so the game's texture coordinates need `v' = 1 - v`. A few files
stop up to 255 bytes short of the end; the missing bytes repeat the last value.

## Roadmap

1. Level files (`.lvl`/`.ptr`): loading with pointer relocation, the scene graph.
2. Level geometry and a free camera to look around a level.
3. Characters: meshes, skeletons and animation.
4. The behaviour scripts (AI) as an interpreter.
5. Collision and physics; Rayman controls.
6. Sound and music.
7. Game flow: level transitions, saves, the HUD.
8. Playable start to finish.

## Legal

Rayman 3 is a trademark of Ubisoft. This project is not affiliated with
Ubisoft. It contains no game data and works only with a copy of the game you
own. The fonts are under the SIL Open Font License (see `assets/fonts`).
