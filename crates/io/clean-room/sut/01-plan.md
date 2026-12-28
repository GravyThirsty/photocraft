# Clip Studio Paint brush files (.sut): plan

## Sources

- The app's public manual, for what its brush settings do. Never its files, its install or its bundled brushes.
- The published SQLite file format, through `craft-sqlite`.
- Published specifications of whatever image formats the samples turn out to hold.
- The sample files below, read with our own scripts.

Not used: the source code of any other `.sut` reader or converter, whatever its licence, and any description of the
format taken from such code.

## Samples

| File | From | Licence | Size | Git blob | State |
|---|---|---|---|---|---|
| `SAH_BrushSmear.sut` | <https://github.com/MCMaricopaAZ/Brushes> at `3d206ece05e1` | CC0-1.0 (the repository's `LICENSE`) | 1,425,408 | `8dfa9262b91f3727e3f0a37c1585fb2a65c89f83` | downloaded; SHA-256 `f1422a7cf275aa7d8567909c6cd80b2eef2fb481d61873e075aec781a5f9a601` |

One file cannot show how a setting varies. The facts it cannot settle stay marked open until more samples are found, and
the importer reports a setting it does not understand instead of guessing.

Looked at and left out: the Clip Studio version of David Revoy's 2023-01 bundle at brushfactory.co. The site converted
it from another app's brushes, so it shows that converter's idea of the format, not the app's. The author's article
also states two different terms.

## Phases

1. Container: is it a database, and which tables and columns does it have?
2. Tip and texture images.
3. Settings with one plain number.
4. Settings held as packed data, pressure curves among them.
5. Freeze, then the importer.

## For the maintainer

- Is one CC0 file and the public manual enough to start from?
- May a contributor export brushes made from scratch, with their consent, so a setting can be seen at two values?
