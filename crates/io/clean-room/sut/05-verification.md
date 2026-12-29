# Clip Studio Paint brush files (.sut): verification

The importer was written from `04-freeze.md` and then run on the public file named in `02-source-log.md`. The test is
`crates/io/tests/it/sut_sample.rs`. The expected values in it were written down before the first run, and nothing was
changed to make it pass.

## Result

The first run passed. One brush came in, outside any folder.

| Setting | In the brush |
|---|---|
| Size, opacity, flow, hardness, spacing | 400 px, 77 %, 46 %, 100 %, 10 % |
| Edge | hard |
| Shape | roundness 48 %, angle 270°: the tip is stored a quarter turn round because it is narrowed across |
| Tip | image, 300 × 122 after the turn |
| Size | follows pen pressure, lowest value 20 % |
| Flow | follows pen pressure through its curve; 0.807 gives 0.137, within 0.01 |
| Angle | 2 % jitter |
| Texture | image, 300 × 300; scale 15 %, depth 97 %, inverted, height mode |

It reported seven settings it could not keep: a setting that falls as the pressure rises, the blending mode, the
varying gap, the texture's scale and mode, the reduced-size tip, and the angle following the pen or the line.

## What this does not show

- This is the file the format was worked out from. Passing shows that the importer follows the frozen page, not that
  the page is right for other files. No second file has been tried.
- The painted stroke has not been compared with one made in Clip Studio Paint.
- Everything `03-derivation.md` marks open is still open. The other tests use files that PhotoCraft's own test code
  writes from the same page, so they cannot settle it either.
