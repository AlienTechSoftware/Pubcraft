# What is missing and what is not proven

[Feature parity](feature-parity.md) goes feature by feature. This is what matters most, in order.

## Missing

1. **Opening `.pub` files.** Microsoft never published the format. Writing a reader needs real files of
   several Publisher versions to test against, with what they should look like.
2. **CMYK and spot colours.** Everything is RGB. Most print shops convert it; some do not take it.
3. **Connectors, curves and freeforms drawn by hand**, and editing wrap points.
4. **Own tab stops, and text that aligns to the baseline guides.**
5. **Email**: sending a publication, and email merge. Picture fields in a merge.
6. **Sections, several business information sets, own building blocks in the gallery.**
7. **Languages of the interface.** English only, and hyphenation too.
8. **EMF, WMF and EPS pictures**, 3-D effects, objects of other programs, macros.

## Not proven

- **Windows and macOS.** The program is built and its tests run there by CI. Nobody has recorded working
  with it there.
- **Real printers.** Pages are handed to the system's printing; what came out of a printer was not
  checked.
- **Screen readers.** Buttons, tabs and fields are announced. What is on the page is not.
- **Very large publications.** There is no measured limit.

## Behaves differently from Publisher

- New publications come with three made-up recipients, to try a merge with. Delete them before a real one.
- Missing fonts are replaced by free ones as wide as the originals where there is one, so lines break in
  the same places but the letters look different.
- Publisher's shortcut where it has one, but not for everything: see
  [keyboard shortcuts](keyboard-shortcuts.md), and File > Options to change them.
