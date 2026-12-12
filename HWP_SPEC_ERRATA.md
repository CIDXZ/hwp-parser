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

**Actual format:** There are 2 additional bytes (possibly a UINT16 field),
making the total 8 bytes. Cell properties (Table 80) follow at offset 8,
not offset 6.

**How we found it:** Reading cell column/row addresses at offset 6 gave
garbage values. Hex dump showed the cell property data starts at offset 8.
Shifting all cell property reads by +2 fixed everything.

**Unknown:** What the extra 2 bytes at offset 6-7 represent. They may be
a version-specific addition or a field the spec omits.

---

## Notes

- Spec PDF: `한글문서파일형식_5.0_revision1.3.pdf` (71 pages, Korean)
- Test file version: HWP 5.0.5.0
- These errata have not been reported to Hancom as there is no known
  public errata process for the HWP format specification.
- Other HWP parser projects (hwp.js, pyhwp, libhwp) have likely
  encountered the same issues independently.
