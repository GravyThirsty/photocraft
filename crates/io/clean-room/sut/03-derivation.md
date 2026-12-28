# Clip Studio Paint brush files (.sut): derivation

All facts come from one file, `SAH_BrushSmear.sut` (see the plan), read with the scripts in `scripts/`. The author's
README lists the brush's settings from memory of an earlier version: it agrees with the file on eight settings and
differs a little on size, opacity and thickness, so it confirms meanings, not exact values.

Marks: **seen** is read directly from the file; **matched** is also confirmed by the README or the public manual;
**inferred** fits everything seen but rests on one example; **open** is unknown.

## Container (`scripts/tables.py`)

- SQLite 3 database, 4,096-byte pages, UTF-8. **seen**. Assumption 1 held.
- `Node` holds one row for each entry of the tool tree: `NodeName`, `NodeUuid`, `NodeNextUuid` (next sibling),
  `NodeFirstChildUuid`, `NodeVariantID`, `NodeInitVariantID`. A link to nothing is the single byte 0. **seen**.
  Assumption 2 held.
- `Variant` holds one row of settings for each `VariantID`. `NodeVariantID` names the current settings and
  `NodeInitVariantID` the ones a reset returns to. The two rows here differ only in `CompositeMode`. **seen**, the
  role of the second row **inferred**. Assumption 3 held.
- `MaterialFile` holds the images. **seen**. Assumption 4 held.
- Columns can be missing in files from other versions. **open** (assumption 9).

## Plain numbers (`scripts/tables.py`)

| Column | Value here | Meaning | How sure |
|---|---|---|---|
| `BrushSize`, `BrushSizeUnit` | 400.0, 0 | Diameter; unit 0 is pixels | README 250: matched in kind, unit inferred |
| `Opacity` | 77 | Percent | README 100: inferred |
| `BrushFlow` | 46 | Percent for each mark; the manual's brush density | inferred from the name and range |
| `BrushHardness` | 100 | Percent | inferred |
| `BrushInterval`, `BrushAutoIntervalType` | 0.1, 0 | Spacing as a part of the size; type 0 is a fixed gap | README "gap .1 fixed": matched |
| `BrushThickness`, `BrushVerticalThicknes` | 48, 0 | Percent; 0 narrows the tip across, 1 from top to bottom | README 50, horizontal: matched; the value 1 inferred |
| `BrushRotation` | 180.0 | Degrees. Which way it turns is **open**, since 180 is the same both ways | README 180: matched |
| `AntiAlias` | 0 | 0 is none; the manual lists none, weak, middle, strong | README off: matched; 1 to 3 inferred |
| `BrushUsePatternImage` | 1 | The tip is an image, not a circle | README "custom": matched |
| `BrushPatternOrderType` | 3 | Position in the manual's list of repeat methods, from 0: 3 is random | README random: matched |
| `TextureCompositeMode` | 4 | Position in the manual's list of texture modes, from 0: 4 is outline | README outline: matched |
| `TextureReverseDensity` | 1 | Inverted | README: matched |
| `TextureScale2` | 15.0 | Percent | README 15: matched |
| `TextureDensity` | 97 | Percent | inferred |
| `TextureForPlot` | 0 | 1 textures each mark, 0 the whole stroke | inferred from the name |
| `BrushUseSpray` | 0 | Spraying on | README no spray: matched |
| `BrushUseWaterColor`, `BrushUseIn`, `BrushUseOut`, `BrushUseWaterEdge`, `BrushRibbon`, `BrushUseRevision` | 0 | Colour mixing, starting and ending, edge, ribbon, stabilising: on or off | inferred from the names |
| `CompositeMode` | 2, and 0 in the reset row | Blending mode. 0 is taken as normal; the rest is **open** | inferred |
| `BrushRotationEffector`, `BrushRotationRandomScale` | 131, 2 | Sources of the angle, and how much random turning | bit 128 random (below); the other bits **open** |

Two lists of the manual (texture modes and repeat methods) match by position, counted from 0, at one place each.

## Packed settings (`scripts/packed.py`)

Assumptions 7 and 8 held. A column named `…Effector` is big-endian: eleven 32-bit integers, then up to two curves.

| Integer | Meaning | How sure |
|---|---|---|
| 0 | 44, the length of this header | seen in all |
| 1 | 496 or 240 | open |
| 2 | Sources: 16 pen pressure, 32 tilt, 64 speed, 128 random | inferred, below |
| 3 to 6 | The lowest percentage for pressure, tilt, speed and random, in that order | inferred, below |
| 7 | 0 in all | open |
| 8, 9 | Byte lengths of the pressure and the tilt curve; 0 is no curve | lengths seen; which curve inferred |
| 10 | 100, or 500 for the colour changes | open |

A curve is three integers (12, the number of points, 16), then that many pairs of 64-bit floating-point numbers, input
and output, 0 to 1. The lengths add up to the end of the data in all fifteen columns. **seen**.

Why the sources are in that order: the manual names pen pressure, tilt, velocity and random. `BrushIntervalEffector`
has sources 16, 64 and 128 and non-zero percentages in the first, third and fourth place only. The three colour
changes have 128 alone and −100 in the fourth place, which only a random change in both directions would need. The
curve that comes with 16 alone is always the first.

## Images (`scripts/images.py`, `scripts/packed.py`)

- `TextureImage` and `BrushPatternImageArray` are big-endian: 8, the number of images, then for each its length in
  bytes, a path, the number 2, a name, the number 1, a catalogue path and 0. Text is a byte length and UTF-16LE.
  **seen**. The path is `MaterialFile.OriginalPath`. **seen**.
- `MaterialFile.FileData` is a tar archive: `catalog.zip`, `info.zip`, `data/*.layer`, `thumbnail/thumbnail.png` and
  `icedata/layerData.xml`. **seen**
- The `.zip` and `.layer` members are not zip files. They are chunks of a 32-bit little-endian length, a four-letter
  type, the data and a CRC-32 of type and data, after the eight bytes `89 43 32 46 0D 0A 1A 0A`. **seen**
- The first data chunk of each looks encrypted. In a `.layer` it covers the start of what the rest shows to be a
  second database. **We did not try to get past it, and the importer does not read these members.** The full-size
  image is therefore not available.
- `thumbnail.png` is an ordinary PNG with transparency, at most 300 pixels on its longer side here (300 × 300 and
  122 × 300). Its paint amount is darkness times opacity. **seen**; the limit of 300 is inferred. Assumption 5 failed
  for the full-size image and held for the thumbnail.

## What one file cannot settle

The direction of the angle, the blending mode numbers, spraying, colour mixing, starting and ending, units other than
0, several tips in one brush, brushes in folders, and files from other versions.
