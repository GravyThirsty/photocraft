# Clip Studio Paint brush files (.sut): frozen format

The importer is written from this page. It was committed before any importer code. A later finding goes in a new
document, not here.

1. Open the file as SQLite 3. Refuse it if `Node` or `Variant` is missing.
2. Each `Node` row whose `NodeVariantID` names a `Variant` row is a brush called `NodeName`. The folder is the names
   above it, following `NodeFirstChildUuid` and `NodeNextUuid`; a link is a 16-byte value, and anything else is no link.
3. Read these `Variant` columns. A missing or empty column keeps PhotoCraft's own default.

| Column | Read as |
|---|---|
| `BrushSize` | Pixels. `BrushSizeUnit` other than 0: the same, with a warning |
| `Opacity`, `BrushFlow`, `BrushHardness` | Percent |
| `BrushInterval` | Spacing, part of the size. `BrushAutoIntervalType` other than 0: the same, with a warning |
| `BrushThickness`, `BrushVerticalThicknes` | Percent across (0) or from top to bottom (1) |
| `BrushRotation` | Degrees |
| `AntiAlias` | 0 is hard-edged |
| `CompositeMode` | 0 is normal; anything else is normal with a warning |
| `BrushUsePatternImage`, `BrushPatternImageArray` | Image tip; the first image is used, with a warning when there are more |
| `TextureImage`, `TextureScale2`, `TextureDensity`, `TextureReverseDensity`, `TextureForPlot`, `TextureCompositeMode` | Texture |
| `BrushSizeEffector`, `BrushOpacityEffector`, `BrushFlowEffector`, `BrushThicknessEffector`, `TextureDensityEffector` | Packed settings |
| `BrushRotationEffector`, `BrushRotationRandomScale` | Bit 128: random turning, percent. Other bits: a warning |

Texture modes from 0: normal, multiply, subtract, compare, outline, overlay, colour dodge, hard mix, height.

Packed settings, big-endian 32-bit: 44, –, sources (16 pressure, 32 tilt, 64 speed, 128 random), lowest percentage for
each source in that order, –, byte length of the pressure curve, byte length of the tilt curve, –. A curve is 12, the
number of points, 16, then pairs of 64-bit floating-point numbers from 0 to 1.

Image references, big-endian: 8, count, then for each: length, path, 2, name, 1, catalogue path, 0. Text is a byte
length and UTF-16LE. The path finds the `MaterialFile` row by `OriginalPath`. Its `FileData` is a tar archive; read
`thumbnail/thumbnail.png`. Nothing else in the archive is read.

These are reported and not imported: `BrushUseSpray`, `BrushUseWaterColor`, `BrushUseWaterEdge`, `BrushUseIn`,
`BrushUseOut`, `BrushRibbon`, `BrushUseRevision` when they are not 0; the packed settings of `BrushInterval`; and any
speed source.
