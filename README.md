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
- **Levels**: all 61 levels load (their memory image with relocated pointers,
  the scene graph, characters, families, the game's text and texture lists).
  The **Levels** page shows what each one holds. They aren't drawn yet.
- **Texture viewer and rework workflow**: browse every texture, export any of
  them as PNG, and the engine uses your edited PNGs in place of the originals.
- **Native fonts**: all text, in the menus and in the game, comes from font
  files by role. Swap a font by dropping a `.ttf`/`.otf` into the rework folder.
  Textures that are text (titles such as "Stage clear") are generated from the
  fonts instead of loaded as images.

## Building and running

```sh
cargo run --release
```

It looks for the GOG version in the usual Lutris and Wine prefixes. If it
isn't found, set the folder in Options → Game data (the game folder, or the
`Gamedatabin` folder inside it).

Settings are stored in `~/.config/remaster-havoc/settings.toml`.

## The rework folder

Everything you change lives in the rework folder
(`~/.local/share/remaster-havoc/rework` on Linux by default, changeable in
Options → Game data). Changes show up within a second while the engine runs.

```text
rework/
  textures/menu/mnu_opti.png    replaces menu/mnu_opti.gf from tex32_1.cnt / tex32_2.cnt
  vignettes/loadingb_01.png     replaces loadingb_01.gf from vignette.cnt (loading screens)
  fonts/game_text.ttf           replaces the font of a role (see Fonts)
  text.toml                     text textures: words and style (see Text textures)
```

A texture comes from, in this order: your PNG, a text texture entry, the
original.

## Reworking textures

The workflow:

1. Open **Textures**. The **Interface** group lists the textures generated from
   text, then the menu, font and loading-screen textures.
2. Use **Export … for rework** (whole folder) or **Export original for
   rework** (one texture). It writes the original as PNG into the rework folder. Existing
   files are never overwritten.
3. Edit the PNG in any image editor. Higher resolutions are fine; keep the
   aspect ratio.
4. Save it. The viewer picks up the change within a second and marks the
   texture **reworked**, and **Reworked / Original** compares the two.

The two tex32 archives share one namespace, as in the game, so one PNG
replaces a texture wherever it is used. Delete a PNG to return to the
original.

## Fonts

All text is drawn from fonts, by role. Each role has a built-in font; a
TrueType or OpenType file named after the role in `rework/fonts/` replaces it.
The **Fonts** page shows every role with a sample and where its font comes
from.

| Role (file name) | Used for | Built in |
| --- | --- | --- |
| `game_text` | Dialogue, messages, the HUD | Inter SemiBold |
| `titles` | Text the game draws as images ("Stage clear", mini-game names) | Lilita One |
| `small_text` | Small print | Inter |
| `menu_title` | Menu headings and entries | Lilita One |
| `menu_text` | Menu body text | Inter |
| `menu_text_bold` | Buttons and labels | Inter SemiBold |

The game's own bitmap fonts (`texts/typoray3.gf`, `polices.gf`) aren't used:
their text is drawn with `game_text` and `small_text`. The game's font sheet
also holds button symbols (arrows, controller buttons). The engine will draw
those as icons once it shows game text.

## Text textures

Some textures are just text: the "Stage clear" and "Congratulations!" titles
and the mini-game names. They are generated from a font instead of loaded as
images, so a new font or new words change them without redrawing anything.
Each is described by an entry: the words, the font role, colours, outline and
shadow. The text goes in the area of the original that held its text, so it
lands where the game's surfaces expect it, at up to 4× the original
resolution.

The built-in entries are in `crates/remaster-havoc/assets/text/titles.toml`.
Entries in `rework/text.toml` replace them (same `path`) or add new ones. The
**Edit text** button in the texture viewer creates that file with
instructions. For example:

```toml
[[texture]]
path = "bonus/stageclear_ps2.gf"      # the texture's path in its archive
text = "STAGE CLEAR"                  # \n starts a new line
font = "titles"                       # a font role
color = ["#ffd629", "#f2b300"]        # one colour, or top and bottom of a gradient
outline = { color = "#1a0c08", width = 2 }
shadow = { color = "#00000070", offset = [2, 2] }

# text on a picture, e.g. a story screen: cover the old text, write the new
[[texture]]
path = "FRANCAIS/Knaar_00.gf"
over_original = true
area = [40, 300, 560, 120]            # x, y, width, height in original pixels
background = "#000000"
size = 18                             # wraps to the area instead of filling it
font = "game_text"
text = "Your own words here."

# keep a texture as its original image
[[texture]]
path = "bonus/en_ship_map_ps2.gf"
enabled = false
```

The mini-game titles had small pictures worked into their lettering
(balloons, a target, a rocket). Generated from a font they are plain
lettering in the original colours. Switch one off as above to keep the
original, or rework it as a PNG.

The app's own menu draws its shapes in code, with colours in
`crates/remaster-havoc/src/ui/theme.rs`.

## Layout

| Crate | What it does |
| --- | --- |
| `crates/r3-data` | Reads the game's files: CNT archives, GF textures, levels (`level/`), finding the install. No graphics dependencies. |
| `crates/remaster-havoc` | The application: window, GPU, menu, texture viewer, the rework folder (`rework.rs`), fonts (`fonts.rs`), text textures (`text.rs`), and `assets.rs`, which every texture lookup goes through. |

Developer options:

- `--page home|levels|textures|fonts|options|data` opens a page directly.
- `--select` picks something on that page: a texture folder or texture
  (`menu`, `menu/mnu_opti.gf`), or a level and optionally an object in it
  (`wood_10`, `wood_10/Rayman`).
- `--screenshot out.bmp [--wait 2]` saves the app's own frame after the given
  number of seconds, then quits.
- `tools/capture.sh out.bmp [options…]` does the same in a headless
  compositor (cage), so no window opens on the desktop.
- `cargo run -p r3-data --example cnt_list -- <file.cnt> [folder…]` lists an
  archive; `--example gf_export -- <file.cnt> <out dir> [folder…]` writes its
  textures as PNG; `--example level_info -- <data folder> <level> [depth]`
  prints a level's header facts and scene graph.
- `R3_PREVIEW=<dir> cargo test -p remaster-havoc -- --ignored previews` writes
  every text texture next to its original, for tuning their style.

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

### Levels (`fix.lvl`, `<level>/<level>.lvl`, `<level>/transit.lvl`)

A level is three blocks of the game's memory saved to disk: the fix (always
loaded: Rayman, the camera, the menu, the game's text), the level, and for
most levels a transit block carried over from the previous one. The first 4
bytes of a `.lvl` aren't part of the block. Pointers inside are stored as
offsets; the `.ptr` file next to each lists them:

```text
u32 count, count × (i32 target file, u32 location)
then 16-byte fill-ins to the end: (u32 location, i32 file, u32 offset, i32 target file)
```

File ids are 0 fix, 1 level, 2 transit. Fill-ins set pointers in other files
(the fix's pointers into the current level). The reader checks every pointer
it follows against these tables, so a misread structure fails at once instead
of producing garbage. The header layouts and the scene graph's node format are
documented in `crates/r3-data/src/level/`.

## Roadmap

1. Level files (`.lvl`/`.ptr`): loading with pointer relocation, the scene graph. **Done** for every level; meshes, materials and the rest of each object follow in the steps that need them.
2. Level geometry and a free camera to look around a level.
3. Characters: meshes, skeletons and animation.
4. The behaviour scripts (AI) as an interpreter.
5. Collision and physics; Rayman controls.
6. Sound and music.
7. Game flow: level transitions, saves, the HUD.
8. Playable start to finish.

Alongside these, a **debug menu** for testing, growing with the engine:

| Feature | Available from step |
| --- | --- |
| Level select, object tree of the loaded level | 1–2 |
| Free camera, noclip, teleport (to a point or an object) | 2, then 5 for noclip on Rayman |
| Spawning objects and enemies | 3–4 |
| Suit powers on demand, with a duration timer | 4 |
| Health, lives, invincibility, game speed | 5–7 |

## Legal

Rayman 3 is a trademark of Ubisoft. This project is not affiliated with
Ubisoft. It contains no game data and works only with a copy of the game you
own. The text texture entries name what the game's titles say, nothing more.
The fonts are under the SIL Open Font License (see `assets/fonts`).
