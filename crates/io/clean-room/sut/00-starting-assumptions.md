# Clip Studio Paint brush files (.sut): starting assumptions

Written 2026-12-28, before any sample file was opened. Every item is **unverified**. This file is committed once and
not edited; the derivation documents say which items held.

What was seen before this file was written: the app's public manual pages on importing and exporting brushes, the
README (not the source) of one converter, and three web searches. They are the first entries of the source log. The
README names features that a conversion cannot carry over, and one search result calls the files SQLite databases.

1. A `.sut` file is an SQLite 3 database and holds one brush or more. *(unverified)*
2. One table is a tree of tools, perhaps named `Node`, with a name for each brush. *(unverified)*
3. A second table, perhaps named `Variant`, holds one row of settings for each brush, one column for each setting.
   *(unverified)*
4. A third table, perhaps named `MaterialFile`, holds the tip and paper texture images as binary data. *(unverified)*
5. The image data wraps a common image format, probably PNG, in a container of its own. *(unverified)*
6. Size, opacity, flow, hardness, spacing, angle and roundness are plain numbers, most of them percentages.
   *(unverified)*
7. What pen pressure changes, and its curve, is packed binary data, one value for each setting it affects.
   *(unverified)*
8. Numbers in packed data are big-endian. *(unverified)*
9. Files made by different versions of the app differ in which columns they have. *(unverified)*
