# SUT implementation notes

How PhotoCraft reads Clip Studio Paint brush files (`.sut`). There is no public specification: the layout was worked out from one public CC0 file and the published SQLite format, then corrected against 52 brushes by six other authors. The record of that work, with what stays unsettled, is in [clean-room/sut](../crates/io/clean-room/sut/). PhotoCraft reads these files and does not write them.

## File layout

A `.sut` file is an SQLite 3 database.

| Table | Read for |
| --- | --- |
| `Node` | Brush and folder names. A node names its first child and its next sibling by 16-byte ID, and its brush by `NodeVariantID`. |
| `Variant` | One row of settings per brush, found by `VariantID`. |
| `MaterialFile` | Tip and texture images, found by `OriginalPath`; missing when there are none. `FileData` is a tar archive, of which only `thumbnail/thumbnail.png` is read. |

`…Effector` columns say what a setting follows. They hold big-endian 32-bit integers: the header size (44, or 48 in newer files), a field that is not read, the sources (16 pressure, 32 tilt, 64 speed, 128 random), the lowest percentage for each source, another unread field, the byte lengths of the pressure and tilt curves, and the highest percentage tilt gives. Tilt runs from 0 for a pen lying flat to 1 for an upright one. A curve is 12, a point count and 16, then pairs of 64-bit floats.

## Mapping into PhotoCraft

[sut_map.rs](../crates/io/src/sut_map.rs) maps each brush to a `BrushPreset`. A missing column keeps PhotoCraft's default.

| File | Brush |
| --- | --- |
| Size, hardness, opacity, flow, rotation, anti-aliasing | The setting of the same meaning |
| Fixed gap, in percent of the brush size | Spacing, 1 % at least. PhotoCraft measures it from the tip's narrow side, so a flat tip gets a larger number. A gap that varies keeps its value at half pressure. An automatic gap becomes the default spacing. |
| Ribbon | Separate marks end to end, with the height of the tip along the line |
| Spraying: tip size, density, random size and angle | Scattering on both axes over the brush size, with the density as its count. Tips tied to the brush size follow the pen with it. |
| Second shape that cuts into the first: mode, size, hardness, gap, thickness, angle, tip, spraying | Dual Brush |
| Thickness | Roundness. Roundness only narrows a tip from top to bottom, so a tip narrowed across is stored a quarter turn round and its angle turns it back. Over 100 % it makes the brush larger and narrows the other side. |
| Size, thickness, opacity and flow following the pen | Shape Dynamics and Transfer: pressure or tilt with its lowest value and curve; random becomes jitter. A small dip in a pressure curve is levelled out. |
| Angle following the line, the pen's lean or its twist; random rotation | Angle control and jitter |
| Random flips | Flip jitter |
| First tip image | Sampled tip; dark, opaque pixels paint |
| Texture image, scale, density, inversion, mode, per-mark | Texture |

Everything else is reported in the result's `warnings`: spraying that gathers in the middle or at the edge, second brush shapes that add to the first, the pen settings and texture of a second shape, tips with colours of their own, colour changes, colour mixing, watercolour edges, tapers, stabilising, blending modes, pen speed, settings that grow with tilt or fall as the pressure rises, a texture's brightness, contrast and rotation, and texture modes with only a near equivalent. Tips and textures come from the reduced-size images in the file, because the full-size ones are in a form that is not documented and that the importer leaves alone.

## Limits

| Layer | Limit |
| --- | --- |
| Engine command (`MAX_FILE_BYTES`) | 512 MiB file |
| Database reader | 20,000 rows and 2,000 columns a table; the values read never exceed the size of the file |
| Images | 2,500 px an edge for tips, 1,024 px for textures, 64 million pixels decoded a file |
| Folders | 16 levels |

A damaged file gives an error or a brush with default settings, never a crash.

## Tests

```sh
cargo test -p photocraft-io --lib sut_map
cargo test -p photocraft-engine --test it -- sut_import
SUT_SAMPLE=<file> cargo test -p photocraft-io --test it -- sut_sample::
```

The tests build their files with `sut_map::testkit`. The public sample is pinned by hash in [sut_sample.rs](../crates/io/tests/it/sut_sample.rs) and is not bundled.
