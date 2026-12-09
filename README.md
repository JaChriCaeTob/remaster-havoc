# Remaster Havoc

A new engine for Rayman 3: Hoodlum Havoc, written in Rust. It runs natively
(Vulkan, Metal or DirectX 12 through wgpu) and reads the data files of your
installed copy of the game. **No game data is included**; you need your own copy
(the GOG release works).

This is a long-term project. Levels can't be played yet. So far it has:

- **The menu and game flow**: Play (New Game, Continue, and quick chapter
  jump), persistent saves (`~/.local/share/remaster-havoc/save.toml`),
  seamless `ChangeMap` level transitions, widescreen HUD (health, target
  health, score, combo, cages, and `JffTxt` subtitles/prompts), Options
  (Display, Sound, Game data), and saved settings.
- **Game data access**: the CNT archives and GF textures are decoded natively
  (all 4,074 textures in the GOG release decode).
- **Levels**: all 61 levels load (their memory image with relocated pointers,
  the scene graph, characters, families, the game's text and texture lists).
  The **Levels** page shows what each one holds.
- **Level viewer**: any level's static geometry in 3D, with a free camera
  (**View in 3D** on the Levels page). It draws the game's materials: up to
  two texture layers, baked lighting, cut-outs, transparency, additive
  surfaces, scrolling and animated textures, reflective water and floors,
  and each sector's fog and background colour.
- **Characters and their scripts**: every character is drawn with the game's
  skeletal and morph animation, and the behaviour scripts of the game run on
  them (see Character scripts), with collision, physics, and Rayman controls
  (see Physics, Playing Rayman).
- **Sound and music**: native readers for the game's DARE sound banks (`.HXC`)
  and audio archives (`Data.hos` 16-bit PCM, `Data.hst` 4-bit Ubisoft ADPCM v8),
  driving 3D positional SFX, character voices, animation sound events, and
  crossfading music/ambiance themes through `cpal`, with volume controls in
  Options → Sound (see Sound and music).
- **Modern water** (Options → Display → Modern materials, on by default):
  real reflections, depth and shore foam, waves that follow each river's
  flow, and ripples where something touches the surface (see Modern
  materials).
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

Settings are stored in `~/.config/remaster-havoc/settings.toml`. Campaign saves
are stored in `~/.local/share/remaster-havoc/save.toml` (override with
`RH_SAVE_FILE`). Session logs are written automatically to
`~/.local/share/remaster-havoc/logs/latest.log` (with the prior run rotated to
`previous.log`; override with `RH_LOG_FILE`).

## Looking around a level

Levels → pick a level → **View in 3D**. The camera starts just behind
Rayman's starting point.

| Input | Does |
| --- | --- |
| Drag with the mouse | Look around |
| W A S D or the arrow keys | Move |
| E or Space / Q | Up / down |
| Shift | Four times faster |
| Mouse wheel | Set the speed |
| F | Splash the water where the camera looks |
| G | Send a gust of wind over the camera |
| P | Play Rayman (Shift+P: put him on the ground under the camera first) |
| Esc | Back to the Levels page |

The overlay shows the camera's position and facing, the same values
`--camera` takes. Reworked textures update while the level is shown.
Flying the camera through modern water leaves a wake.

### Playing Rayman

With *Character scripts* on, **P** hands the keys to Rayman. WASD is the
stick, space jumps (press it again in the air for the helicopter, hold it to
keep gliding), the left mouse button or K shoots, the right mouse button or
Shift strafes, C or Ctrl crouches. These press the keys the game binds its
actions to, as its own options menu would rebind them, and the game's
bindings make its actions from those (see Physics, Input). His own scripts
read the actions and the stick and move him; the engine does the physics
underneath (see Physics). The camera is a modern orbit
camera: the mouse turns it directly (raw motion, the cursor is captured
while playing), it drifts back behind Rayman when the mouse has rested for
a moment and he is moving, and it moves in front of walls instead of going
through them (it keeps out of what you see, not just the game's coarser
collision meshes; plants, glass and water let it through). Rayman's wake
ripples modern water.

| Input | Does |
| --- | --- |
| Mouse | Turn the camera |
| W A S D or the arrow keys | Run (relative to the camera) |
| Space | Jump (hold for the helicopter) |
| Left click or K | Shoot |
| Right click or Shift | Strafe |
| C or Ctrl | Crouch |
| Mouse wheel | Camera nearer or farther |
| P or Esc | Back to the free camera |

`--view <level> --play` starts playing right away; `--play-here` (after
`--camera …`) first puts Rayman on the ground under the camera, a debug
teleport (his intro scripts place him at the start and walk him into the
level, so the teleport waits until he has stood still on the ground for
half a second). `--stick x,y` holds the stick (right,
forward) while playing, `--hold jump|shoot|strafe|crouch` holds a button
(`--hold shoot@6.5` from 6.5 s on) and `--tap …` presses one for a tenth of
every second, for checking
movement, the charged shot and throws without input. Rebinding and
controllers come later (step 8).

A level starts the way the game does: Rayman walks in along the level's
arrival path (the director of the arrival holds him and sends the camera
along), and the keys are his once he stands; in `wood_10` that is about 4
seconds.

## Modern materials

`crates/remaster-havoc/assets/materials.toml` gives materials a modern look,
chosen by the texture on their first layer; `rework/materials.toml` adds or
replaces entries. Two kinds exist:

**Water** replaces the original water texture with a physically based
surface. Each frame the level is rendered mirrored in the nearest water
plane for reflections (Fresnel-weighted), the opaque scene's depth tells how
much water lies in front of the bed (clear water shows it, deep or murky
water turns to the water's colour, the shallows get foam), waves made from
layered noise drift along the original texture's scroll direction (rivers
flow downstream), and a 64 × 64 unit ripple simulation around the camera
(wave equation on the GPU, 60 steps a second) adds rings wherever something
disturbs the surface: a splash bobs a few times, so it throws several
rings. The water's colour comes from the original texture. Entries set how
clear the water is and how strong its waves are:

```toml
[[material]]
texture = "maraisbego/mar_eau2.gf"   # the swamp
kind = "water"
clarity = 1.5                        # units you see into the water
waves = 0.35                         # 0 to 1
# color = "#20302c"                  # instead of the original texture's
```

The built-in table covers the swamp, the moor's ponds and lake, the forest
rivers and the tower's pool. Waterfalls keep their original look for now.
Turning Modern materials off draws everything as the original did,
including the reflection trick below.

**Foliage** makes plants move in the wind: forest leaves and the painted
tree crowns, grass, bushes, flowers, fir trees, roots that hang from above.

```toml
[[material]]
texture = "wood/wood_veg02.gf"
kind = "foliage"
sway = 0.5        # how far the plant bends: 1 is a bush or grass, less for stiff things
flutter = 1.0     # how much the leaves shake, 0 to 2
# hanging = true  # roots and vines: bend from the top instead of the base
```

The wind is not a wave function. It has three layers, as in a field seen from
a hill. A **steady wind** wanders in direction and drifts in strength, with
calm spells and stronger spells, and blows in patches that travel with it.
**Gusts** are fronts that roll through the level: a gust has a steep leading
edge, a long fading push behind it and a rebound after it (plants swing back
past upright), is a few dozen units wide, and arrives at random intervals,
more often in stronger wind. A plant that a gust passes bends in turn and
springs back, so one can watch a gust cross a field, and nothing is stored per
plant: where a gust is decides how a point moves. Leaves also **shake**
harder the harder it blows, each leaf in its own time, between a slow
flutter and a quicker one at fixed rates. (A rate that followed the wind
would race every time a gust went by, and the faster the longer the level
had run, since the phase is time × rate.) The same
level always has the same weather (seeded by its name); G sends a gust.

Plants bend as a whole, from their base (a plant is what stands together
within a few units), with a bend that keeps their length, and each leaf
or clump shakes around its own centre. Mirrored copies of the scene that levels
build under water for reflections don't move, since modern water renders the
real scene instead.

### Cloth

**Cloth** is flags, banners, tents, tarps and curtains that the same wind
moves (`render/cloth.rs`). The levels hold them as plain meshes. That mesh is
the cloth's rest pose: with no wind it is exactly what the artists made, and
the wind displaces it while a weak pull (the cloth's weight and the fabric's
memory of its shape) brings it back. Nothing sags, flies off or ends up where
the artists never put it.

```toml
[[material]]
texture = "mountain/mo_3flags.gf"
kind = "cloth"
pin = "top"        # which points are fixed, see below
stiffness = 0.3    # 0..1: low flutters and folds, high is a tarp
hold = 0.15        # 0..1: pull back to the authored shape (a tent 0.45, a banner 0.15)
wind = 1.2         # how much the wind moves it, light fabric more
# reach = 0.4      # how close to other geometry (units) counts as touching
```

**Fixed points** are what keeps a flag from breaking, so they are decided
carefully, from the level itself:

- **contact** (always): every point that touches other solid geometry is held:
  the pole, the post, the curtain rail, the ground a tent is staked into.
  Water, glows, fading cards and other cloth hold nothing.
- **`pin = "top"`**: also the highest points, for banners and curtains that
  hang from their upper edge.
- A piece of cloth that nothing holds stays a still mesh, and so does any
  loose part of a mesh that nothing holds, and cloth that is held nearly
  everywhere (more than 70%). The level log says how many pieces move and how
  many stay still.

The solver is position based: the mesh's points are welded by position, every
edge keeps its length, every pair of triangles that share an edge keeps from
folding too sharply, and every free point is tethered to the pin it hangs from,
so it can never get farther from it than the cloth itself reaches. If a point
ever goes wrong (not a number, or far outside the cloth's reach) the piece goes
back to its authored pose. The air pushes on each triangle with the square of
its speed through the air, the wind comes from the same weather as the plants
(a Rust copy of the shader's `wind_at`) with small fast eddies on top, and
levels with strength 0 stay still. Cloth is simulated at 60 steps a second
within 350 units of the camera. There are no collisions yet: a flag can blow
through its pole.

### Level lights

The levels' point lights (spherical, hotspot and type 7 lights, about 23,000 in the
61 levels) shine on the level for real, per pixel, with a normal taken from the
surface, and the nearest few cast shadows. The level's own lighting is baked
into its vertex colours (radiosity that already includes these lights: vertices
within a light's radius are 10 to 20 percent brighter than at its edge), so the
lights are added to it: the baked colour keeps 82 percent of its value, the
lights add their share (55 percent of their colour, bent over so a light four
times brighter than white doesn't burn out, and less where the surface is
already bright). Characters keep the per-vertex lighting of step 3, and glows
are light themselves.

A light belongs to its sector, as in the game: it lights what lies inside the
sector's box and fades out over the last two units, since the boxes are only
roughly where rooms end. Lights that reach more than 40 units are the game's
sky fill for characters and are left out. The lights are put in a grid of cells
(4 units, wider in big levels; `render/lights.rs`) when the level loads, each
cell listing the brightest 24 that reach it; the level shader looks up its
pixel's cell and loops over those. A test builds the grid of all 61 levels.

Shadows (`render/light_pass.rs`): the lights nearest to the camera (3 with
*Few*, 6 with *Many*, none with *Off*) get a cube shadow map of six 512 pixel
faces. What stands still in the level is drawn into a cache once, when the
light gets its slot (two lights a frame at most); every frame the cache is
copied and the characters near the light are drawn over the copy, so their
shadows move for next to nothing. A light that has a shadow keeps it unless
another one clearly beats it. Edges are soft (nine taps), and the surface is
pushed along its normal by about a texel so it doesn't shadow itself.

*Level lights* and *Light shadows* are in the options. The lights never flicker
or switch on and off: no script of the game does it (the scripts' light calls
only light characters, see Character scripts), so there is nothing in the
original to follow, and flicker would be a modern addition. Not done yet:
cloth, plants and water in the shadow maps, and the lights on characters and
water.

### Wind in each level

`assets/wind.toml` gives every level a **strength** and a **turbulence**
(0 to 1), chosen from what the level is: the game's chapters and whether a
level is outdoors, in a cave or in a building. `rework/wind.toml` replaces
entries (`[default]` there sets the value for levels without one).

| Strength | Turbulence |
| --- | --- |
| How hard the wind blows. 0 is no wind at all (indoors, caves, factories); 0.3 a breeze; 0.6 steady wind on open heath; 0.85 a storm on a summit. It also sets how strong the gusts are. | How varied the wind is. Low is steady, in one direction. High swirls: the main direction wanders further, gusts come more often, from changing directions, with eddies between. |

| Level | Strength | Turbulence |
| --- | --- | --- |
| Fairy Council chambers, menu rooms, temple halls | 0 | 0 |
| Clearleaf Forest (`wood_*`, `intro_10`, `intro_15`, `menumap`) | 0.22–0.35 | 0.45–0.6 |
| The Bog of Murk (`swamp_*`, `raz_map`) | 0.08–0.17 | 0.3–0.4 |
| The Land of the Livid Dead (`moor_*`) | 0.55–0.66 | 0.5–0.55 |
| The Desert of the Knaaren (`knaar_10`) and its caves (`knaar_20`–`69`) | 0.62 / 0.04 | 0.6 / 0.3 |
| The Summit Beyond the Clouds (`mount_*`, `sentinel`) | 0.75–0.85 | 0.6–0.7 |
| The sea (`sea_10`) | 0.8 | 0.45 |
| Hoodlum Headquarters (`fact_*`, `snipe_00`) | 0 | 0 |
| The Tower of the Leptys (`tower_*`, `lept_15`) | 0.12–0.5 | 0.35–0.6 |
| Skating courses, bonus levels, the rest | 0.2–0.4 | 0.3–0.4 |

## Character scripts

Every character of a level with a *mind* runs the game's own behaviour
scripts (`r3-sim`), on a fixed clock of 60 ticks a second that is independent
of the frame rate (the renderer blends between ticks). Each tick the animation
clock advances first, then each active character's reflex and rule run. A
behaviour is a list of scripts, all run from the top every tick; changing
behaviour (`ChangeMyComport` and friends) takes effect on the next tick, and
a behaviour that changes itself stops there for this tick (a rule that calls
`ChangeMyComport`, a reflex that calls `ChangeMyComportReflex`; changing the
other one goes on). The game's scripts are written for this: Rayman's running
rule sets his stopping animation when the stick is let go and goes on to a
rule that waits for it to end, and its later scripts would put the running
animation straight back. A script can wait on a meta action (`Wait`, a
timer, an animation ending): it suspends at that node and resumes from it,
also inside blocks and macros. Scripts change a character's state and
animation, so characters now pick their poses by themselves instead of
looping their first one.

**States.** When a state's animation ends, the character goes on to the
state's *next state* by itself, mind or not (Rayman's jump goes from rising
to falling so); a state whose next state is itself, or that has none, loops.
A state also lists *transitions*: asked for state B, a character in state A
plays the state A names for B first, whose next state leads on to B
(falling, then asked to stand, Rayman lands first). A transition whose
linking is 1 starts the new animation as far through as the old one was:
the walking, running and tiptoeing cycles are linked so, and keep the feet
in step; `ChangeActionSmoothProportional` does the same. Of the 14,940
transitions in the 61 levels, 13,235 go through a state whose next state is
the target. States can also prohibit others, but no state of the game does.
The smooth changes (`ChangeActionSmooth(state, frames)` and its kin, about
4,600 calls in the 61 levels) blend from the old animation: it is held at
the frame it had reached, and the new one takes over channel by channel over
that many of its own frames (`BlendFrom` in `r3-sim`, `pose_with` in
`r3-data`). The exe's handler (0x4c9f80) passes a frame count on only for
the smooth calls; a plain `ChangeAction` cuts.

*Character scripts* in the options switches this off: every character then
plays the animation of its starting state and follows the next states, as in
step 3.

**Objects of the level.** The scripts move, turn and hide the level's placed
objects (the game's *super objects*: `SetSPOCoordinates`, `RotateSPOAroundX/Y/Z`,
`ChangeSPOSighting`, `SPO_ChangeFlag`; 1,925 objects in the 61 levels, platforms,
doors, rotating decorations). The simulation keeps where each is, the renderer
rewrites its vertices when it changes (hidden ones are squeezed to a point), and
the objects attached to it go with it. Characters turn about their own axes
(`RotatePersoAround…`, `SetFullPersoOrientation`, `ChangeSightingAccordingTime`),
can be resized (`ZoomPerso`) and hidden (`ActChangeSpoFlag`). Turns are in
degrees (`RotatePersoAroundZ(180f)`, `RotateVector(PadGlobalVector, 90f, …)`;
one script converts a camera angle with `RadianToDegree` before turning by it),
and `FactorAnimationFrameRate` is a percentage (100 plays an animation at its
own speed).

**Colliders.** Characters leave each other messages: a kind, numbers, vectors
and characters, written with a priority (`"Rayman".(SetColliderType(50, 14))`,
`SetColliderReal`, `SetColliderVector`, `SetColliderActor`) and read by the
receiver (`HitByCollider`, `GetColliderType`, `GetCollider…`) until it clears
them (`ReinitCollider`). A message only replaces or fills one of the same or a
lower priority, which is how a cut scene keeps the camera while Rayman tells it
every tick how to follow him. The kinds are the scripts' business: for Rayman 14
is the walk into a level, 13 a teleport, 0 being hurt; for the camera 3 is
following Rayman.

**Zones and hits** (`zones.rs`, `search.rs`, `hit_points.rs`). Apart from the
body that moves it, a character carries zones of spheres and boxes from its
collision set: *detection* zones (ZDD) notice a character standing inside
them, and *exchange* zones (ZDE) touch other exchange zones (a fist, an
enemy's body, a switch). Which zones are on follows the state: a change of
state switches on the ones the family lists for it, and scripts force single
zones on or off over that (`ForceActivationZDE(n)`, `LibereActivationZDE(n)`
hands it back). A ZDE type is a mask of the zone material's bits. The
conditions (`CollidePersoAllZDDWithPerso`, `CollidePersoZDENoWithPersoTypeZDE`
and the rest) answer as the game does: a detection zone holds a character
whose position, in the zone owner's frame, lies in one of its shapes, and
that is in the world (its mind awake); exchange zones touch when their shapes
overlap. A hit is then a collider message: the scripts find whom they hit
with `PersoLePlusProche(Extended)(mask)`, the nearest other character whose
custom bits hold the mask (the upper 32 bits for `Extended`), within the
range `ACTIndiquePlageValeur` sets and leaving out the one
`SetCharacterNotResearched` names, both only until the mind's turn ends; and
with `CibleLaPlusProche(AvecAngles)(Extended)` for auto-aim inside a horizontal
and vertical cone (which Rayman's lock-on strafe uses so thrown fists curve
toward an aimed target while un-aimed fists fly straight). So
Rayman's close punch looks for bit 62 within 3 units and sends it collider
255; his flying fist looks for bit 46, tests its ZDE against the target's and
sends 250; an enemy hit takes off hit points, and switches and crates react.
Custom bits start as the game info's (and come back when a character starts
again), numbered from 1 by the scripts. Hit points are bytes: the value, its
maximum, the highest the maximum goes and what the first two start as;
`AddHitPoints` stops at the maximum, `SubHitPoints` at nothing, and so on for
the whole family (`…HitPointsMax`, `…ToInit`, `…ToMax`, `…AndGet…`).

**Gem and lum trails** (`cheap.rs`). Generators that lay out rows of gems or
lums along a path (`BEN_Gen_pick_*`) keep them as *cheap character lists*
(`CreateCheapCharacterList`, `AddCheapCharacter`, `TestCheapCharacterList`,
`GetClosestCheapCharacter`, `SetCheapCharacterListTimer`,
`GetReactivateCheapCharacter`, …): one list holds up to many positioned items
with an optional reactivation timer and aura sprite, drawn using the template's
model without spending a full actor slot per item.

**Camera** (`camera.rs`). The game's `StdCamer` character drives the full set
of `Cam_…` procedures and functions (`Cam_UpdatePosition`, `Cam_Change*`,
`Cam_SetFlag*`, `Cam_Force*`, `Cam_SaveConstants`/`Cam_RestoreConstants`,
`Cam_ComputeTargetWithTgtPerso`, `Cam_GetBestPos`, …). During normal play the
viewer's modern orbit camera stays in charge and syncs its position and forward
vector into `StdCamer` each tick so scripts see the live view; while
`cinemascope` is active the viewer follows `StdCamer`'s own scripted position
and target.

**Animation events.** Animations carry events at frames: sounds, and the *user
events* scripts ask about (`UserEvent_IsSet3(3, position, direction)`: when a
foot lands, when an attack hits, when to fire). Each animation's events are
read through its reference in the state (a count and an array of 12-byte
records: what happens, the frame, the channel); what happens is a code and a
kind, kind 3 being user event `code − 6`. Events fire when the animation clock
passes their frame, and scripts get the position and direction of the
event's channel: Rayman's running rule asks for event 3 with where and which
way, to launch effects at his feet.

**Waypoint graphs.** All 1,220 graphs scripts name are read (nodes, the kind of
each waypoint, arcs with capabilities and weights). Scripts can ask for a
waypoint's kind and change it, find the closest waypoint of a graph, and build
ways: the cheapest way between two waypoints, or a walk along the arcs from a
waypoint, which a character then walks by index (`NetworkBuildOrderedPath`,
`NetworkBuildRandomCircularPath`, `NetworkGetIndexOfWPInMSWay`…). The
ordered and random walks are the exe's (0x4ce970): from the start, again and
again the cheapest arc (a roll of the dice for the random one) to a node not
yet on the way, until none leads on; a round way needs an arc back to the
start. The order of the graph's list only breaks ties. Rayman's arrival in a
level is such a walk: in moor_00 he appears in a swirl high up and glides
down the arrival graph, whose start is the last node of its list. What the game
doesn't say is guessed from how its scripts use the calls: the modes of
`ChangeTypeOfWP` (0 takes kinds away, 1 sets, 4 adds, 5 restores), which arcs a
walker may take, and `CollisionWP` (inside the waypoint's radius).

**Who thinks.** A character's mind, dynamics and animation are governed by its
engine-read `stdGame` custom bits (`0x45d850` and `0x4517b0` in the exe,
numbered from 1 by scripts): bit 17 (`0x10000`) stops its mind, bit 16
(`0x8000`) stops its dynamics, bit 14 (`0x2000`) stops its animation, and bits
19/20/23 (`0x40000`/`0x80000`/`0x400000`) stop animation, mind or dynamics
beyond the character's *too-far limit* (most characters 70 units, Rayman 100;
scripts change it with `ChangeTooFarLimit`, and `IsTooFar` asks it) even on
always-active characters. Bit 21 (`0x100000`: `StdCamer`, `ODA_Director`,
`global`) and the always-active flag/list otherwise keep a character thinking
from anywhere until it sets bit 17 or bit 20. Health lums (`LAU_mLums`) rely
on this: their first rule sets bit 20 and a limit of 5, so they sleep until
Rayman walks within 5 units (including the two always-active red lums of
`wood_10`), then clear bit 20 and fly to him. Arrival generators
(`ODA_GenArrival`) shut themselves down with `ChangeManyCustomBits(106496,
106496)` (bits 14, 16, 17) + `BreakAI` once Rayman finishes walking in. Hit
points come from the game info too (see Zones and hits; the maximum is 40 for
Rayman and the global character, which keeps the health the HUD shows in its
`Int_60`).

**Characters made during play.** Every level has an *always* pool: templates
(Rayman's fist, the flying lum of a picked-up score gem, dark lums,
projectiles; 441 in all levels) and 40 slots, each with its own character data.
`GenerateObject` with a template takes a free slot: the copy gets the
template's mind, states and look, starts from its first rule where it is
generated, and scripts name it by its slot. A copy that ends (`KillPerso`)
frees its slot for the next; when none is free, an ended copy of another
template is taken. The viewer draws the copies with their template's model.
Picking up a score gem works this way: within reach of Rayman the gem makes
a flying copy, which circles his head, adds the points (to the gratificator's
variables) and rises away.

**Sub-animations.** A family lists animations its characters play over the
state's own, on some of their channels: Rayman's shot is made of them. The
scripts start one (`StartSubAnim(n, a, once)` and the `…WithFrame`,
`…Smooth` versions), let it end at its end (`EndSubAnim`) or stop it
(`StopSubAnim`), and ask about it: `IsInSubAnim` while it plays,
`IsSubAnimNearEnd` when the next tick takes it past its end, and
`IsSubAnimPlaying`, which despite its name is true when it does *not* play
(the engine's condition is the opposite of `IsInSubAnim`, and Rayman's
scripts read it so). One that doesn't end at its end loops, round by round.
Its channels replace the same channels of the state's animation (blended in
over a few frames for the smooth ones), so the fist winds up and throws while
the legs run. A tap of the shoot button winds up and throws (sub-animations
7, 8, 12 for the left fist); held, the fist charges in a loop (9, 10) and is
thrown when let go. The fist itself (`ALW_Poing_I2`) is made and flies about
35 units a second, straight or (strafing, with a target) on a curve, about
20 units out; then it shows the glove and flies back to Rayman's hand
(`GetModuleAbsolutePosition`: the channel of his animation with that id) and
ends within 2 units of it, about 1.1 s after the throw (its script ends it
after 2 s whatever happens). On the way out its character is hidden and what
shows is the trails it launches every tick (see Effects).

**Effects.** `LaunchAGO(kind, position, direction, material, value)` starts
the engine's particle effects. Two kinds are done, the two that draw the
flying fist (`r3-sim/src/effects.rs`, read from the exe: kinds from 10000 go
to a switch of particle classes at 0x4b1420). Each keeps two trails of up to
64 points, picked by the sign of the value, and draws with the material given
when a trail starts. A launch adds a point; each tick a new point starts at a
life of 191 and loses one a millisecond; its size follows a table of the
engine's (it swells, then shrinks: the half side is the table's value at
`(255 − life) / 5.1` over 60 or 135) and its alpha is `life / 255`; three
points are filled in line between the newest point and the one before. Kind
10014 draws squares facing the camera (the glow), kind 10012 squares across
the direction it was launched with (the ring round it). The value sets the
trail's colour, a pale blue at 0 to an orange at 1. The squares are drawn
with the characters, in the level's own materials (loaded with the level:
every visual material a script names).

The glow of a charging fist is no particle: it is part of Rayman's mesh, the
ring of power (`sfx\ringofpower_slide.tga`) round the whirling fist, and his
script slides its texture along as the charge builds,
`FixeDecalageTexture(material, 0, Int_136 × 50 / 2000)` over two seconds. The
exe (0x4c5a30, 0x485c30) takes hundredths and fixes the first layer's offset
there; the sim keeps the offsets (`World::texture_offsets`) and the renderer
moves the texture of every material made from that visual material. Kinds of
`LaunchAGO` that aren't done are counted in `Effects::missed` (the play
example prints them).

**`PS2_MagicBox`.** Despite its name, on PC this is a switch of questions to
the program (function 237; the exe's handler at 0x4d5820 shares it with
`FormatMemCard` and `GetDefaultLanguage`), and it answers what the exe
answers: 1531, 1612, 1615, 4001 and 6000 give 1; 1532 gives 1 when checks on
the installed game's files pass, as they do for a game installed as shipped;
6001, 6002 and 6003 (leaving a level revisited from the menu, the credits)
give 0 for now; everything else 0. It matters: Rayman's running jump and his
shot ask 1531 at random (`if RandomInt(0, n) then if PS2_MagicBox(1531)
…`), and answering 0 lost about two of three running jumps. (An older table
of names, five entries off here, had put the name on the text box function.)

**Small things the exe does differently from what one would guess.**
`Sinus` and `Cosinus` take degrees (the handler at 0x4db840 multiplies by
π/180 first); `FixePositionPerso` also stops the character (0x50ab40 zeroes
its speed); `Operator_VectorMulScalar` takes the scalar on either side. All
three show in Rayman's entry into a level: through a door he hops along
`Vector_176 + Vector_21 × ms + up × 5 × Sinus(ms × 0.18)`, half a turn a
second, with `Vector_21 = 0.001 × (Vector_23 − Vector_176)`, and his place is
fixed every tick; in radians, with no speed and with gravity building up
under him, the hop flickered up and down each tick in one place.

**Internal lights.** The scripts never change the level's lights: no script of
the game calls anything that switches or flickers a sector light (see Level
lights). What they do call is `ActivateInternalLight` and
`SetInternalLightParams`, a light a character carries for itself: Rayman in the
cut scenes, the glow of a fly, the colours of the credits. They are read as an
ambient glow, the direction a light shines along, and its colour, and added to
the character's lighting; the meaning of the three parameters is read from how
the scripts use them.

What the scripts reach beyond themselves comes with the later steps, or isn't
worked out. Until then a call the simulation doesn't know does nothing and
answers neutrally, and is counted: `run_level` lists these by how often the
game's scripts make them (`run_level all` sums all levels), and the HUD of the
viewer shows how many kinds there are. What doesn't work yet:

- Around hits: zones on a character's channels (the `…Module…` conditions),
  the remaining zone calls (`GetActivationZDE`, `FixePositionZDE`, `ActiveZDR`,
  `SetNoCollisionZdeWithProjectile`), and the flag that hides a character from
  `PersoLePlusProche`. The search looks through every character, not only those
  of the nearby sectors as the game does.
- Sound `SND_…` (step 6), and the HUD, text, cut scenes, score and the other
  effects (`LaunchAGO` but for the fist's trails, `JffTxt…`, `StartCine`,
  `R3SetScore`, step 7). The black bars of `ToggleCinemascopeOn` are recorded
  (`World::cinemascope`, switching the viewer to `StdCamer`) and not drawn.
- What aims at things around the player: `NearerActorOfFamilyInFieldOfVision`
  (the bit mask isn't family numbers; it is matched against something not found
  yet), `NetworkCloserWPOfType`, the magic points (`LitPointsDeMagie…`).
- Sound events of animations (step 6).
- Modules (bones): `GetModuleSighting`, `SetModuleAbsolutePosition`,
  `RotateModule…`, `SetPersoAtModulePosition`: head turning, things carried in a
  hand. They need the skeleton's pose in the simulation and a way to override it.
- Mesh and texture effects the scripts ask of the renderer (`SkinMaterial`,
  `SinEffect_…`, channels switched off).
- Functions whose use is still unclear: the unnamed ones and
  `GetTractionFactor`.
- `SetBrainComputeFrequency` is ignored on purpose: an awake character thinks
  every tick (about 0.2 ms a tick for all 224 characters of `wood_10`).

## Physics

Characters with movement zones (the ZDM spheres of their collision set) move
by the engine's rules in every state that has a *mechanics card*
(`r3-sim/dynamics.rs`). The level's collision meshes (4,985 triangles in
`wood_10`) are put in a 4-unit grid; a body is the first zone's sphere
(Rayman's: 0.8 units round a point 0.8 above his feet). Each tick, after the
scripts have run:

1. In states whose card has the *animation* flag, the animation moves the
   character: each frame of it carries a step in the character's own axes
   (Rayman's walk 0.1 forward a frame, his run 0.225, at 60 frames a second;
   his feet slide back by as much while they are on the ground). Every moving
   animation of Rayman's has the flag, and his walking and running rules ask
   for no speed. Gravity keeps the vertical speed unless the step has one
   (climbing); a script's own proposal wins over the animation (the strafing
   walk proposes its speed and slows its animation to match).
2. The speeds scripts asked for apply: a *proposed* speed is where the
   horizontal speed goes (with the card's inertia flag the speed keeps
   `inertia` of the difference per 1/60 s, so 1 ignores proposals, as in the
   air after a jump; without it the speed is the proposal), an *imposed*
   speed replaces the speed along its axes (last, after gravity), and with no
   proposal and no inertia nothing carries the speed over: the character
   stops, on the ground or in the air. Speeds asked along the character's own
   axes (`ProposeSpeedY`, `ImposeSpeedY`) work as in the engine (read from
   its code at 0x5185a0 and 0x518150): the tick's own move (the animation's
   step, or nothing) is turned into the character's axes, the asked axes
   replace its own and it is turned back, so the other axes keep the move's
   and not the speed left from the tick before (otherwise the curving fist,
   which turns towards its target every tick, keeps its sideways speed and
   spirals around the target).
3. Gravity pulls by the card's value, or by what `SetMechanicGravityFactor`
   sets in its place (the "factor" is the gravity itself: Rayman's fall sets
   40 where his card has 25), the speed limit flag caps each axis, and
   scripts switch the card's flags on and off (`SetMechanicGravity(1)`,
   `SetMechanicInertiaXYZ`…) until the next state.
4. The body moves in steps of half its radius and is pushed out of what it
   touches: ground (up to about 46°, a normal at least 0.7 up) holds it up
   without sliding it down; walls, and slopes steeper than that, push it out
   across and never up, and take away only the speed into them, so a
   character walking into a steep slope stops instead of gliding up it, and
   one standing on it slides down. Ceilings take away the speed into them.
   Walking down a slope or a small step keeps it on the ground; walking off a
   ledge makes it fall. It is carried by a moving object it stands on. (The
   cards' own slope limit is 1 in every card of the game, so it can't be
   what decides.)
5. Characters don't turn by themselves: scripts turn them. Rayman turns
   towards the stick through `"StdCamer".(ReadAnalogJoystick(…))`, which
   each of his moving rules calls every tick: with its sixth and seventh
   numbers set (off while strafing) it turns him past a dead zone, keeping
   the fifth number's share of the turn per 1/60 s (0.8 walking, 0.9
   running); what its third, fourth and last numbers do isn't known.
6. What it touched is the collision report scripts read: `CollideWithGround`,
   `CollideWithWall`, `CollideWithCeiling`, `CollideWithWater`,
   `CollideWithNothing`, the surface's flags
   (`CmtIdentifierContainsMask(GetCollideMaterialType2(1), …)`: kind 1 is the
   ground, 2 a wall, 3 a ceiling, 4 water, read from how the scripts pair them
   with death, lava and water flags), its point, normal and collided super
   object (`GetSPO_GetCollidedSPO`, `GetSPO_GetCollidedWallSPO`,
   `GetSPO_GetCollidedCeilingSPO`). Secondary active ZDM spheres (such as
   Rayman's hands and swimming head sensor) are probed alongside the primary
   body so `ZDMCollideWithGround/Wall/Ceiling` (testing the character's own ZDM
   sphere flags) and `IsZDMCollideWithGround/Wall/Ceiling` (testing the level
   surface's flags) report climbable walls (`0x0040`), hangable ceilings
   (`0x0020`), grabbable ledges (`0x0004` via `GetHandsCollidePoint`),
   trampolines (`0x0002`) and water (`0x4000`/`0x2000`). `SetMechanicNeverFall`
   checks for ground directly under the body so a character stops at a ledge
   instead of stepping off, and `ReadAnalogJoystick` maps stick Y to vertical
   motion in climb mode (`mode == 2`).

Scripts also cast rays into the level (`GetCollisionPoint`, `GetCollisionVector`,
`GetCollisionPointMaterial` with a surface mask) and compute jumps
(`JumpImpulsion`: the speed that throws from one point to another rising a
given height; an estimate, the original's formula isn't known).

Input: the fix lists the game's input actions by name (`Action_Sauter`,
`Action_Tirer`, `Action_Strafe`, with `Key_` and `Pad_` versions), and the
scripts test them by address (`PressedBut`, `JustPressedBut`, `ReleasedBut`,
`JustReleasedBut`). Each action has a binding in the data, a small formula in
prefix order over keys, pad buttons, the stick, the mouse and other actions
(`r3-data/src/level/input.rs`): `Action_Sauter` is `Key_Sauter` or
`Pad_Sauter`, `Key_Sauter` is key C (keys are DirectInput scan codes),
`Action_Helico` is `Action_Sauter` again, so a press of jump in the air is
also the helicopter, and the text and menu actions test the shooting key
(space) directly. Every tick all bindings are worked out from the keys and
buttons held (`r3-sim/src/controls.rs`), the "just" ones against the tick
before. The viewer presses the keys of the game's `Key_` actions for its own
layout; typed sequences (cheat codes) and mouse axes are not played. The stick is measured from −100 to 100 as the scripts
expect (`InputAnalogicValue2(0) < 5` is their dead zone). The pad fields are
read once a tick and scripts may scale them for the rest of it (Rayman's
landing does `PadGlobalVector *= 0.25`): `PadGlobalVector` is the stick
turned by the camera, `PadRotationAngle` the degrees from where Rayman looks
to it (a rule turns him by it once it passes 7).

What the card's fields do is worked out from how the game's data uses them
(raymap names the flags). Not done yet: slides, the turns animations may carry
(each frame has a quaternion too; none of Rayman's turns), `PadSector`, and
bodies pushing each other. `cargo run --release -p r3-sim
--example play -- <level> [seconds] [x,y] [Action_…]` plays a level without
a window with the stick and buttons held (pressed with the keys the game
binds to them) and traces the main character; `INPUT="5:+Action_Sauter
5.2:-Action_Sauter 6:stick=0,0"` presses, lets go and moves the stick at
those seconds, `STATES=1` prints every change of state and of the
sub-animations playing, `NEW=1` traces the characters made during play
(Rayman's fist), `AT=x,y,z[,fx,fy]` places Rayman at coordinates, `NEAR=<name>`
puts Rayman next to a character (`NEAR_DIST`
units away, facing it with `FACE=1`) and traces it, `TRACE=a,b` traces more
characters with their hit points, and `ZONES=1` prints each zone test that
finds a touch (ZDD, ZDE), once while it lasts. `cargo run
--release -p r3-sim --example states -- <level> <character>` lists a
character's states with their animations, next states, transitions and
user events. `--example floor_under -- <level> x,y` lists the collision and
drawn triangles straight above and below a point (with the objects nearest
to it when there are none), and `--example graph -- <level> lvl:0x…` prints
a waypoint graph's nodes, places, kinds and arcs.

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
| `crates/r3-sim` | The simulation of a level: its characters and the interpreter for their behaviour scripts, on a fixed 60 Hz clock. No graphics dependencies; the viewer asks it for each character's state, animation frame and place. |
| `crates/remaster-havoc` | The application: window, GPU, menu, texture viewer, the level viewer (`viewer.rs`) and renderer (`render/`), the rework folder (`rework.rs`), fonts (`fonts.rs`), text textures (`text.rs`), and `assets.rs`, which every texture lookup goes through. |

Developer options:

- `--page home|levels|textures|fonts|options|data` opens a page directly.
- `--select` picks something on that page: a texture folder or texture
  (`menu`, `menu/mnu_opti.gf`), or a level and optionally an object in it
  (`wood_10`, `wood_10/Rayman`).
- `--view wood_10` opens a level in the viewer; after it,
  `--camera x,y,z,yaw,pitch` places the camera (angles in degrees, as the
  viewer's overlay shows them).
- `--splash` and `--gust` go after `--view`: splash the water where the camera
  looks, or send a gust of wind over the camera, once the level is shown.
- `--screenshot out.bmp [--wait 2]` saves the app's own frame after the given
  number of seconds, then quits.
- `tools/capture.sh out.bmp [options…]` does the same in a headless
  compositor (cage), so no window opens on the desktop.
- `cargo run -p r3-data --example cnt_list -- <file.cnt> [folder…]` lists an
  archive; `--example gf_export -- <file.cnt> <out dir> [folder…]` writes its
  textures as PNG; `--example level_info -- <data folder> <level> [depth]`
  prints a level's header facts and scene graph.
- The scripts have their own tools. `cargo run -p r3-data --example ai_stats --
  [level…]` counts what the levels' minds hold (all levels without names);
  `--example ai_dump -- <level> [character] [all]` prints a character's
  behaviours as readable script (the characters with a mind when none is
  named); `--example ai_sigs -- function|procedure|condition` lists how the
  game's own scripts call each one (argument counts and kinds), and
  `--example ai_where -- function|procedure|condition <index> [count]` shows
  where one is used.
  `cargo run --release -p r3-sim --example run_level -- <level> [seconds]
  [--actors] [--watch <name>] [--rayman x,y,z]` runs a level's scripts without
  a window, lists what each character did and which calls the simulation
  doesn't do yet, most used first.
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

Static geometry (`level/geometry.rs`) hangs off the scene graph's
GeometricObject nodes: node → physical object → visual set (levels of detail)
→ mesh. A mesh has its vertices and normals, up to four sets of per-vertex
blend weights, and elements; triangle elements carry a material, their
triangles and separate texture-coordinate indices per UV map. Materials list
up to four texture layers, each with a blend operation, a UV map, wrapping and
scrolling. The baked lighting is per instance (one colour per vertex, values
above 1 included; the renderer clamps them like the original's `D3DCOLOR`).

Engine space is right-handed with Z up; front faces wind counter-clockwise.
Texture V runs bottom to top, the decoded images top to bottom, so the
renderer uses 1 − v. Scroll speeds are per frame at 60 frames a second.

Reflections are faked in the level geometry, not rendered: under reflective
water and floors the levels hold mirrored copies of what should show in them
(houses, lamps, windows; textures named `*_reflect2`, `mar_miror*`). The
surface's second texture layer has operation 9 and a `*_reflect1` texture,
black with an alpha mask: alpha is how strongly each spot reflects, so that
much of the mirrored copy shows through. Water, wet roads and polished
floors in swamp_50/60/81–83, moor_60 and tower_30 use it. The renderer draws
blended geometry under such a surface before the surface itself.

Animated textures replace a material's first texture with a list of frames,
each with a duration. The unit is taken as a tenth of a second: blinking eyes
are listed as 20 units open and 2 closed, flame sprites as 1 unit per frame,
and raymap sets a texture animation speed of 10 for Rayman 3. This isn't
confirmed against the original executable.

Sectors (`level/sector.rs`) carry their lights. A fog light (type 6) sets
the fog (colour, start and end distance, amount at both) and the background
colour the screen is cleared to. The renderer uses the fog of the sector the
camera is in (highest priority, then smallest), as raymap does.

The always pool (`level/mod.rs`) hangs off the level header: a list of the
templates (entries of next, previous, header, the template's number, its
character), the always blocks, the first of which holds the 40 slots (super
objects of 0x80 bytes, each a character with its own data), and the list of
always-active characters (next, previous, header, character). A character's
standard game info (`level/scene.rs`) has its hit points, their maximum and
the highest the maximum goes at 0x1d to 0x1f, its custom bits now at 0x20
(two u32: bits 1 to 32, then 33 to 64) and as they start at 0x2c, flags at
0x29 (0x40: always active; 0x04 is set while the character is in the world),
what the hit points and maximum start as at 0x34 and 0x35, and the too-far
limit at 0x37.

### Behaviour scripts (the AI)

Each character with behaviour has a *brain*, which points to a *mind*: its model
(the behaviours it can have), its intelligence (the *reflex* and *rule* behaviour
it is in now) and its DSG memory (the variables its scripts use, typed, with their
starting values; 35 types, arrays included). A model lists *behaviours*
(12 bytes: a pointer to its scripts, one to its schedule, a count), the scripts
of a behaviour, and macros (8 bytes) the scripts call as subroutines. All 61
levels read; as everywhere, each pointer followed is checked against the
`.ptr` tables, and a test reads every script of every level.

A script is a list of 8-byte nodes: a 4-byte parameter, 2 bytes of data, the
indent, and the type. The indent gives the tree: the node list is a tree in
prefix order, with statements at indent 1, so a node's children follow it at
the next indent. An `If` has its condition as a child and is followed by
sibling `Then` and `Else` nodes. The kinds in use: keywords (`If`,
`Boucle`/loops, `Break`, the `IfN` timers…), operators (assign, compare, the
arithmetic, `.` for "of that character"), conditions, functions, procedures,
meta actions (the ones a script can wait on), constants, DSG variable
references, and references to actions, behaviours, characters, families,
models, waypoints, graphs, sound events and texts. Each node's index refers to
a name table, which the game doesn't store; the names are the ones raymap lists
(`ai_names.rs`): 37 keywords, 29 operators, 178 conditions, 876 procedures, 12
meta actions, 20 fields and 451 functions.

**The function table of raymap is five entries short for the PC game.** From
function 209 on, the game's index is raymap's index plus five; five functions of
the PC version aren't in its table (they are `UnnamedFunction204` to `208` here).
This was found by looking at how each function is used: with raymap's names,
`GetNbFrame` got graphs as arguments and function 448 did not exist. A test pins
a few anchors (`NetworkTestTheEnds` at 203, `NetworkGetTypeOfWP` at 213,
`GetPersoSighting` at 245, `AGO_GetHandle` at 448). The region around 226 to
240 (`GetTractionFactor`, the `PS2_MagicBox` calls) is the least certain.

The `ai_dump` example prints a level's scripts as pseudo-code, which is the quick
way to check a reading against what a character is doing.

## Sound and music

Rayman 3's audio lives under `World/Sound/` in Ubisoft's DARE format, decoded
natively at runtime without bundling any audio files:

- **Sound banks (`FIXE.HXC` + `<level>.HXC`, `r3-data/src/sound.rs`)**: binary
  containers holding `CEventResData` (events referenced directly by script
  `SoundEventRef` IDs and `AnimEvent` `kind == 0` frame codes),
  `CPCWavResData` (looping flags, per-language localization tables, gain in dB),
  `CPCWaveFileIdObj` (RIFF headers with `datx` byte offsets into the archives),
  `CRandomResData` (weighted random variations), `CSwitchResData`, and
  `CProgramResData` (multi-segment music and ambiance themes). All 62 `.HXC`
  banks parse to exact EOF.
- **Audio archives (`Data.hos` and `Data.hst`)**: `Data.hos` holds 16-bit
  little-endian PCM (mostly short SFX); `Data.hst` holds 5,696 streams in 4-bit
  Ubisoft ADPCM v8 (music, ambiance, voices), decoded natively with embedded
  sync-state reloads matching `Rayman3.exe` (`0x42bf90` / `0x42c4d0`).
- **Simulation (`r3-sim/src/sound.rs`)**: all `SND_*` script procedures,
  functions and conditions (sound/voice/music/ambiance/menu/jingle requests,
  theme save/restore stack, stops, pauses, 0–127 volumes, rolloff distances,
  `SND_IsVoicePlaying`, `SND_IsMusicPlaying`, `SND_IsEventValid`) and animation
  sound events emit device-independent `SoundCommand`s.
- **Playback (`remaster-havoc/src/audio.rs`)**: a stereo software mixer on
  `cpal`'s default output device with linear-interpolation resampling, constant-power
  3D panning and distance rolloff around the active camera, smooth music and
  ambiance crossfades, jingle ducking, background decoding of `Data.hst`
  streams, live playback status feedback into the simulation, and silent
  fallback when no output device is available (or with `RH_NO_AUDIO=1`). Volume
  sliders and mute live in Options → Sound.

## Roadmap

1. Level files (`.lvl`/`.ptr`): loading with pointer relocation, the scene graph. **Done** for every level; meshes, materials and the rest of each object follow in the steps that need them.
2. Level geometry and a free camera to look around a level. **Done**: static geometry with its materials, baked light, reflective surfaces, animated textures, and sector fog with the background colour, for every level. (The PC levels have no lightmaps: no material uses the lightmap operation, and `lightmap/lm.tga` is a texture the engine fills at runtime.)
3. Characters: meshes, skeletons and animation. **In progress**: every character with a model (3,256 in the 61 levels) is drawn in its current state with the game's skeletal animation (skinned on the CPU), looping and following each state's next state. Characters are lit by the lights of the sector they stand in (`render/lighting.rs`): its ambient light, its parallel lights (they shine along their Z axis), and the four strongest point lights at their place (spherical, hotspot and type 7 lights, full strength inside `near`, fading to nothing at `far`; the cone of spot lights is not read yet, so they act as point lights), shaded per vertex; light colours can exceed 1 or be negative, a dark light. Characters outside every sector with lights get a soft light from above. **Morph animation** (faces, mouths, wings that flap): an animation names, per channel and frame, up to ten *morph targets* with how far to go (0 to 1). A target is a *patch* in the character's object list (a visual set of kind 1: the mesh it applies to, and offsets for some of its vertices), so a morphed mesh is its vertices plus each target's offsets times its progress, applied before skinning; progress blends smoothly between frames. A test checks, for every morph in the 61 levels, that the target patches the mesh of the channel it morphs. **Shadows**: characters cast real-time shadows onto the level (`render/shadow.rs`, `shadow_map.rs`). The sun is the strongest parallel light of the sector the characters stand in (the sky light when there is none), and its share of the sector's light sets how dark a shadow is. Characters near the camera (within 90 units) are drawn into one 2048² depth map from the sun; the level shader looks it up with a nine-tap soft comparison and darkens what lies behind. The map is fitted to the characters in coarse steps and moved in whole texels, so edges don't crawl. Characters don't shadow themselves, and the level's own baked lighting casts nothing. Off with *Character shadows* in the options. The state changes come from the scripts (step 4); lip sync from the game's sound is still to do.
4. The behaviour scripts (AI) as an interpreter. **Done** as far as scripts go (`r3-sim`, see Character scripts): all scripts of all 61 levels are read and run on a fixed 60 Hz clock, with suspending at waits, behaviour switches, loops, timers, characters generated from the pool of their kind, and the game's variables. Everything the scripts ask of the engine that belongs to a later step (collision, input, camera, sound, HUD, waypoint networks) does nothing and answers neutrally until then; the viewer counts those calls.
5. Collision and physics; Rayman controls. **Done**: the level's collision, bodies with gravity, slope slides (`surface::SLIDE`, `slope_limit`, `SetMechanicSlide`, `MecSetSlideFactorXYZ`), horizontal body-to-body separation, the scripts' speeds and mechanics, the collision report (including secondary ZDM sensors for swimming, climbing, hanging, ledge grabs, trampolines, `NeverFall` and collided SPOs), the game's input actions and 8-way `PadSector`, colliders, animation events, movement taken from the animations, turning towards the stick, module/channel visibility and transform overrides (`ActivateChannel`, `DeactivateChannel`, `SetModuleAbsolutePosition`, `RotateModule*`, `ChangeModuleSighting`, `ZoomModule`, `SetPersoAtModulePosition`), the game's `Cam_…` camera calls (synced with the viewer's modern orbit camera and followed during `cinemascope`), and playing Rayman in the viewer (see Physics, Playing Rayman). Rayman walks into the level, then walks, runs, stops, strafes, falls, jumps and glides with the helicopter, and winds up, charges and throws his fist (sub-animations, auto-aim homing while strafing), by his own scripts; steep slopes and walls stop him; states follow their next states and transitions, and the input actions come from the game's own bindings. Activation by distance, hit points, the always pool (characters made during play) and cheap character lists (gem and lum trails) are in: score gems, gem trails and health lums are picked up. Fist trails, 3D `LaunchAGO` swirls/sparkles/crosshairs (`AGO_GetHandle`, `AGO_ReInit`, `AGO_Kill`), and hits between characters (detection and exchange zones, nearest-character and auto-aim search, hit points) are in: punches and the flying fist hit enemies, switches and crates.
6. Sound and music. **Done** (see Sound and music): native DARE `.HXC` bank reader, `Data.hos` PCM and `Data.hst` 4-bit Ubisoft ADPCM v8 decoder, all `SND_*` script calls and animation sound events, real-time `cpal` 3D positional mixer with music/ambiance crossfades, and Options → Sound controls. Remaining polish: lip-sync mouth channel animation and sector reverb.
7. Game flow: level transitions, saves, the HUD. **Done**: `ChangeMap` and `Begin2DMenu*` transitions carrying persistent `SaveState` across levels; `SAV2_*` scalar/array save slots, `R3GetScore`/`R3SetScore`, `R3GetNbCage`/`R3SetNbCage`, and `SetBooleanInArray` persisted to `~/.local/share/remaster-havoc/save.toml`; **Play** main menu page with New Game, Continue, and chapter quick-start; `JffTxt_*` / `IntToText` / `FloatToText` / `FormateTexte*` text formatting with markup cleanup; and a widescreen HUD (health bar, target enemy health bar, score/combo/cages card, `cinemascope` letterbox bars, save indicator toast, `LaunchAGO(262)` screen fade, and F3 debug telemetry toggle).
8. Playable start to finish.

### Modernization track

Modern effects run alongside the steps. Each goes in at the first step that
provides what it needs, behind a setting, so the original look stays one
switch away:

| Needs | Step | Modernizations |
| --- | --- | --- |
| The level renderer | 2 (now) | Modern water (**done**). Waterfalls, lava and acid as flowing modern surfaces. Plants swaying in the wind (**done**: gusts that roll through the level, per-level strength and turbulence; **cloth** done: flags, banners, tents, tarps and curtains with fixed points taken from the level, see Cloth; hanging chains and cloth collisions with characters, at step 5, still to do). Skies with moving clouds where levels have only a flat colour. Bloom on lums, lamps and glows; tone mapping and per-level colour grading; ambient occlusion; volumetric fog and light shafts in the forests. Dynamic lighting from the levels' own lights (**done**: real point lights with shadows, see Level lights; flicker and switching wait for the scripts' light calls to reach the renderer). Anti-aliasing and resolution options. The BC7 texture cache. |
| Characters | 3 | Real-time shadows for characters (**done**; the level's own shadows later). Character lighting from the sector lights (**done**), spot light cones, rim light. GPU particles for lum trails, sparkles and splashes. |
| AI scripts | 4 | Effects tied to game events: hits, power-ups and suit transformations with modern particles and screen effects. |
| Collision, physics, Rayman | 5 | **Reactivity** (plants already sway in the wind; this adds what bodies do to them): plants that bend away when Rayman or an enemy walks through them, water ripples and splash particles from every body, footprints in snow and mud, grass that springs back. They share one interaction field around Rayman, built like the water's ripple field, that bodies push into and plants and water read. Also: the modern orbit camera with raw mouse input, movement feel options (jump buffering, coyote time), a simulation step decoupled from the frame rate for smooth play above 60 fps. |
| Sound | 6 | 3D positional sound (**done**), music crossfades (**done**), reverb by sector, higher-quality resampling. |
| Game flow | 7 | Widescreen HUD that scales (**done**, 16:9 safe frame, health/target/score/cages/subtitles), persistent saves & chapter replay (**done**), photo mode (the free camera, **done**), a speedrun timer, accessibility: colour-blind-friendly lums, assist options. |
| Playable | 8 | Controller support with button prompts, full rebinding (several keys per action, mouse buttons), a modding guide for reworks and materials. |

Planned for later, from the level lights (see Level lights):

- Lights that flicker and switch on and off, as a modern addition (the game's
  scripts never do it). Each light already carries an intensity (0 or 1).
- Cloth, plants and water in the lights' shadow maps (only the level's static
  geometry and the characters cast now).
- Characters and water lit by the same per-pixel lights. Characters keep their
  per-vertex lighting from the sector lights, and water has none.

Planned for later, from the scripts (see Character scripts):

- With step 5: what still aims at things around the player
  (`NearerActorOfFamilyInFieldOfVision`, `NetworkCloserWPOfType`); with step 6:
  `SND_…` and the sound events of animations; with step 7: `LaunchAGO`, the
  HUD and text calls, cut scenes, score and magic points.
- Modules and bones (head turning, carried things), `ChangeActionRandom`,
  mesh and texture effects (`SkinMaterial`).
- The unnamed functions 82 to 86 and the uncertain region around 226 to 240.
- A debug view of one character's mind (behaviour, script position, variables)
  in the debug menu.

Planned for later: a **compressed texture cache**. Reworked PNGs stay the
format you edit; the engine converts each one once to a GPU-compressed format
(BC7, with mipmaps) in a cache folder and converts it again only when the PNG
changes. That keeps video memory and load times low for large reworks (all
textures at 4× would take 5.7 GiB uncompressed, about 1.4 GiB as BC7). The
original textures stay uncompressed: they are small and compression would
blur them. The renderer's texture upload accepts compressed data from step 2
on, so the cache only touches the asset side.

Alongside these, a **debug menu** for testing, growing with the engine:

| Feature | Available from step |
| --- | --- |
| Level select, object tree of the loaded level | 1–2 (the Levels page, done) |
| Free camera, noclip, teleport (to a point or an object) | 2 (free camera done); 5: Shift+P puts Rayman under the camera (done), noclip on Rayman next |
| Splash the water (F), ambient ripples on or off | 2 (done) |
| Spawning objects and enemies | 3–4 |
| Suit powers on demand, with a duration timer | 4 |
| Health, lives, invincibility, game speed | 5–7 |

## Legal

Rayman 3 is a trademark of Ubisoft. This project is not affiliated with
Ubisoft. It contains no game data and works only with a copy of the game you
own. The text texture entries name what the game's titles say, nothing more.
The fonts are under the SIL Open Font License (see `assets/fonts`).
