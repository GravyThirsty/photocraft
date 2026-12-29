# Clip Studio Paint brush files (.sut): second verification

The importer was changed as `06-wider-samples.md` says and run again on the same 52 brushes and on the first one.

| | First run | Second run |
|---|---|---|
| Files that open, one brush each | 52 | 52 |
| Spacing of 1,000 % | 35 | 0; the widest is 151 % |
| Brushes that lose a setting that follows the pressure | 17 | 7, whose curves really fall |
| Angle that follows the line or the pen | none | 41, counting the 3 ribbons below; the other 11 have nothing to follow |
| Thickness over 100 % cut without a word | 13 | 0; the tip is stretched, with a warning |
| Second shape and colour changes left out without a word | 7 and 13 | 0; they are reported |

`05-verification.md` gives the first brush a spacing of 10 %. That came from the wrong reading of the gap. It is now
1 %, the closest PhotoCraft spaces marks, for a gap of 0.1 %.

## Painted strokes

Each brush then painted the same curved stroke with rising and falling pressure, at 44 px or less, and we looked at all
52. Lines are continuous, stamps stand side by side, and beads turn with the line.

This showed one more fault. A ribbon with an automatic gap got the usual close spacing and smeared (2 brushes). A ribbon
now lays its tips end to end and turns them with the line. That this is what a ribbon does is **inferred** from the
manual, which says the tip's shape follows the stroke. PhotoCraft does not bend the tips.

The height of a ribbon's image runs along the line at angle 0. Two of the three ribbons show it: a strand drawn from top
to bottom has an angle of 190°, and a row of figures standing side by side has 90°. The third fits either way.
**inferred**. Which of the two directions along the line is up is still **open**; the importer stands the figures upright
on a line drawn from left to right.

## What this does not show

- No stroke has been compared with one made in Clip Studio Paint.
- The readings in `06-wider-samples.md` were worked out from these 52 brushes, so the second run is a check of the
  importer, not an independent test of the readings.
- Colour mixing (19 brushes), tapers (36), second shapes (7) and spraying (5) are still left out, so those brushes will
  paint differently.
