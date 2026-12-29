# Clip Studio Paint brush files (.sut): 52 more brushes

`04-freeze.md` was worked out from one brush. This page records what 52 others by six authors showed, and changes the
frozen reading where they contradict it. It was written before the importer was changed.

## Samples

Each pack was downloaded from its author's own page on itch.io with the user's consent, read with our own scripts and
the importer, and kept out of the repository. None carries an open licence such as CC0. The terms are the authors' own
words, shortened.

| Pack | Brushes | Terms | SHA-256 |
|---|---|---|---|
| <https://ed-of-all.itch.io/5x-free-brushes-for-clip-studio-paint> | 5 | Personal and commercial use; no resale or upload elsewhere | `70824c2a9bee087d…` |
| <https://ed-of-all.itch.io/7-free-misc-csp-brushes> | 7 | Royalty free | `b7391305a47e7f3b…` |
| <https://voistly.itch.io/june2024brushes> | 9 | Free use; no resale or redistribution | `04eea62233ad769b…` |
| <https://crvptozoology.itch.io/brush-pack-2> | 13 | Free to use | `84b85345fb55af68…` |
| <https://grimpapuff.itch.io/clip-studio-paint-oval-ribbons> | 16 | Royalty free; no resale or redistribution | `eab35a86768e3f4f…` |
| <https://mrduplicat.itch.io/clipstudiopaint-lineart-mix-brush> | 2 | Free; nothing else stated | `3f496eca9eafbdef…`, `6b076807849fbd5e…` |

## The first run, before any change

All 52 files opened and gave one brush each. No file failed, but opening is not the same as being right:

- 35 brushes got a spacing of 1,000 %, the highest there is, and paint separate marks where a line belongs.
- 17 warned of a setting that falls as the pressure rises. In 7 of them a curve rises and only has a
  small dip.
- 52 warned that the angle no longer follows the pen or the line. In some it never did.
- 13 have a thickness over 100 %, which was cut to 100 % without a word.
- 7 have a second brush shape, and some change colour. Neither was mentioned.

## What changes

| Setting | Frozen reading | New reading | Why |
|---|---|---|---|
| `BrushInterval` | Part of the size: 0.1 is 10 % | Percent: 0.1 is 0.1 % | Fixed gaps go from 0.1 (the first brush) to 151. As parts of the size, 151 is a gap of 151 brush widths. The first author's ".1" is the number the app shows |
| `BrushInterval` with `BrushAutoIntervalType` other than 0 | The gap | Not used | The manual sets the number only for a fixed gap. Brushes made for smooth lines hold 79.4 and 117.1 here |
| `BrushThickness` over 100 | 100 | Stretches the tip instead of narrowing it | Values reach 372. That the other side keeps its length is **inferred** |
| `BrushRotationEffector`, bits 1 and 2 | A warning | No meaning for the import | Set in all 53 files, also where nothing drives the angle. **open** |
| The same, 64 | A warning | The angle follows the line | All 16 beaded and ribbon brushes that must turn with the line have it |
| The same, 16 and 32 | A warning | The pen's lean, and its twist | The manual lists lean, twist, line, random. The third and the fourth are 64 and 128. **inferred** |
| Packed settings, integer 10 | open | The highest percentage, for tilt | It is over 100 wherever tilt is a source of the size; the lowest tilt value there is often 100, which would leave nothing to vary |
| Tilt curve, input | open | 0 is a pen lying flat, 1 an upright one | Every tilt curve in use falls. Read the other way, an upright pen would paint at up to 635 % |
| `BrushPatternReverseHorizontal`, `BrushPatternReverseVertical` | not read | 2 is a random flip | Position in the manual's list, from 0, as with three other lists. **inferred** |

Confirmed: the order of the four lowest percentages. Sources 32 and 160 come with 100 in second place, 80 with a value
in third place, and 128 with one in fourth place.

Also seen: the packed header is 48 bytes in newer files, and integer 0 gives its length, so the curves are still found.
Its extra integer is open. Files without images have no `MaterialFile` table. One brush says it has an image tip and
holds no image.

## How the importer treats them

- A pressure curve that ends higher than it starts is kept and its dips are flattened, with a warning.
- A setting that grows with tilt is left out with a warning. PhotoCraft's tilt can only reduce a setting, and an upright
  pen then paints the set value.
- An automatic gap becomes PhotoCraft's usual spacing, with a warning.
- A thickness over 100 % makes the brush larger by that factor and narrows the other side, so the tip keeps its
  proportions. This comes with a warning.
- A second brush shape, colour changes, marks that overlap by the darker one, and a texture's brightness, contrast and
  rotation are reported.

## Still open

Which way the angle turns and from which side it starts, the blending mode numbers (all 52 are 0), units other than 0,
and how close any stroke is to the original.
