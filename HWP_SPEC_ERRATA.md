# HWP 5.0 Spec Errata

Deviations found between the official HWP 5.0 format specification PDF
(`한글문서파일형식_5.0_revision1.3.pdf`) and the actual binary format
produced by Hancom Word.

Discovered while building an HWP parser in Rust, verified against
real HWP files produced by modern versions of Hancom Word.

---

## 1. BorderFill binary layout (Table 23)

**Spec says:** Border data is stored as three separate arrays:

```
UINT8 array[4]    (4 bytes)  - 4 border line types
UINT8 array[4]    (4 bytes)  - 4 border line widths
COLORREF array[4] (16 bytes) - 4 border line colors
```

Laid out as: `[T T T T] [W W W W] [CCCC CCCC CCCC CCCC]`

**Actual format:** Border data is stored as per-side structs:

```
4 x { UINT8 type (1) + UINT8 width (1) + COLORREF color (4) } = 24 bytes
```

Laid out as: `[T W CCCC] [T W CCCC] [T W CCCC] [T W CCCC]`

**How we found it:** Hex dump of a typical BorderFill record with solid
black borders on all sides:

```
00 00 01 01 00 00 00 00 01 01 00 00 00 00 01 01 00 00 00 00 01 01 00 00 00 00
props  side 0 (6 bytes)  side 1 (6 bytes)  side 2 (6 bytes)  side 3 (6 bytes)
```

Parsing as separate arrays gives nonsensical border colors like
`rgb(1,6,0)` because the width bytes get mixed into the color reads.
Parsing as per-side structs gives clean `rgb(0,0,0)` (black) for every side.

**Impact:** The total byte count is the same (24 bytes either way), so the
spec's "32+n" total size and the fill info offset at byte 32 remain correct.
Only the internal layout of the 24 border bytes differs.

**Side order:** left(0), right(1), top(2), bottom(3).

---

## 2. Border type values are shifted by +1 (Table 25)

**Spec says:** Border line type values start at 0:

| Value | Type |
|-------|------|
| 0 | Solid (실선) |
| 1 | Long dash (긴 점선) |
| 2 | Dotted (점선) |
| ... | ... |

**Actual format:** Value 0 means "no border" (not in the table at all).
Solid borders use value 1, long dash uses value 2, etc.

| Value | Type |
|-------|------|
| 0 | None (no border) |
| 1 | Solid (실선) |
| 2 | Long dash (긴 점선) |
| 3 | Dotted (점선) |
| ... | ... |

**How we found it:** Every table cell with visible borders had type=1 in
the binary data. If 0=solid per the spec, we'd expect 0, not 1.

---

## 3. LIST_HEADER is 8 bytes, not 6 (Table 65)

**Spec says:** LIST_HEADER contains:

```
INT16  (2 bytes) - paragraph count
UINT32 (4 bytes) - properties
Total: 6 bytes
```

**Actual format:** The paragraph count takes 4 bytes, not 2, so the
properties sit at offset 4 and the header is 8 bytes:

```
UINT32 (4 bytes) - paragraph count     (offset 0)
UINT32 (4 bytes) - properties          (offset 4)
Total: 8 bytes
```

Cell properties (Table 80) follow at offset 8, not offset 6.

**How we found it:** Reading cell column/row addresses at offset 6 gave
garbage values. Hex dump showed the cell property data starts at offset 8.
Later, comparing documents saved both as .hwp and .hwpx showed that the
properties word is at offset 4: cells that HWPX marks `vertAlign="CENTER"`
have `20 00 00 00` there (bit 5 set), while reading at offset 2, as the
spec's layout implies, gives 0 and loses the vertical alignment.

---

## 4. TABLE "Row Size" is a cell count, not a height (Table 74)

**Spec says:** `UINT16 array[NRows]` at offset 18, named Row Size.

**Actual meaning:** The number of cells in each row. A 4 column row with no
merges stores 4, which is nonsense as a height in HWPUNIT. HWPX stores the
same table with explicit `hp:cellSz` heights per cell and nothing per row.
Use the cell heights if you need row heights.

---

## 5. Equations are their own control, not a 'gso '

Equations use the control id `eqed`, with the same common object header as
`gso ` and an `HWPTAG_EQEDIT` child record holding the script. A parser that
only looks for EQEDIT under `gso ` controls finds no equations at all.

---

## 6. BinData stream names are hex and keep the original extension

Streams in the BinData storage are named `BIN` + 4 **hex** digits + the
original extension, which can be anything and any case (`BIN0003.WMF`,
`BIN000A.png`). List the storage instead of guessing names.

---

## Notes

- Spec PDF: `한글문서파일형식_5.0_revision1.3.pdf` (71 pages, Korean)
- Test file version: HWP 5.0.5.0
- These errata have not been reported to Hancom as there is no known
  public errata process for the HWP format specification.
- Other HWP parser projects (hwp.js, pyhwp, libhwp) have likely
  encountered the same issues independently.
