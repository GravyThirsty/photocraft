# Clip Studio Paint brush files (.sut): comparison with the authors' strokes

`07-wider-verification.md` ends with "No stroke has been compared with one made in Clip Studio Paint". The authors of the
52 brushes show strokes on their pages, and one page shows the app's own stroke previews for its 16 brushes. We compared
these pictures, by eye, with strokes PhotoCraft painted with the imported brushes: a straight one with falling pressure
and a wave, at 60 px or less, and at up to 150 px where the size mattered. Where a gap could be measured in a picture, it
was measured as a part of the mark's height. This is behaviour seen in public pictures; the app was not run.

## What was wrong

| Seen in the pictures | What the importer did | Now |
|---|---|---|
| Flat ovals stand apart: 25 % thick with a gap of 50 % (Really ribbon 3) | Ran together, because PhotoCraft measures spacing from the tip's narrow side | The gap is a part of the full size |
| Ovals with a gap of 100 % that varies with pressure (Really ribbon 5) stand about 50 % apart | 100 % apart | A varying gap keeps its value at half pressure, here 50 % |
| The wings of a ribbon with a gap of 74.5 % touch (Winged Jewel) | Left gaps | Every ribbon lays its tips end to end |
| Bubbles of many sizes, scattered (Bubble) | A row of equal bubbles | Spraying becomes scattering |
| Dry, grunge and ink brushes paint a rough, filled line | Thin or smooth lines | Spraying, and the second shape as a Dual Brush |

## What the pictures confirm

- **Confirmed**: a ribbon stands upright on a line drawn from left to right (Zombies). `07` left this open.
- **Confirmed**: angles that follow the line, thickness over 100 %, and the pressure curves of size, thickness and
  opacity, for the 16 oval brushes, which match the pictures closely.

## Read from the pictures and the files

- `BrushSpraySize` is the size of one sprayed tip and `BrushSprayDensity` the number in a step. **inferred**
- With `BrushSpraySizeSyncBrushSize`, the sprayed tips shrink with the brush under light pressure: the dry brush draws a
  thin line there. **inferred** from that one brush.
- `DualBrushCompositeMode` counts like the texture's mode, and 0 does not cut. **unsettled**: only 1 and 7 were seen
  cutting, and the results resemble the pictures without settling it.

## What still differs

- Colours: a tip that has colours, or white inside an outline, paints in one colour by its darkness. Flower, Fire, Winged
  Jewel, DNA, Bubble and Ivy show it; the ivy's leaves are outlines and not filled. The import now says so.
- Spray paint has no drips, and Caterpillar has no second ring or changing colours: their second shape adds to the first.
- Flower uses only its first image; the picture alternates two.
- The june2024 blender is loose dots where the picture shows a dense, grainy block. Its second shape uses mode 7, as the
  grunge painter's does, and the grunge painter looks right, so the cause is not known.
- The june2024 inkbleed is paler at middle pressure, and Rakeler 2 breaks into dashes where the picture is continuous.
- The Lineart brushes change width in steps, as the curve in the file does; the picture looks smooth.
- The two Roundlers and the Smudgeler fade smoothly where the picture shows grain.
- Colour mixing, tapers and stabilising are still left out.
- The pictures do not say how hard the pen was pressed or at which size, so they settle shape and rhythm, not exact
  widths or strength. The corrections were worked out from the brushes they were then checked on.
