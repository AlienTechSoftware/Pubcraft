# What is missing and what is not proven

[Feature parity](feature-parity.md) goes feature by feature. This is what matters most, in order.

## Missing

1. **The rest of `.pub` files.** Most of what is on a page is read, but [not everything](pub-format.md#what-is-not-read),
   and Pubcraft cannot write them.
2. **More languages.** The interface has English and five translations that still need native-speaker review.
   Date fields and inserted monthly calendars cover the same six locales. The calendar templates use their supplied labels.
3. **Hundreds of templates.** There are 21 built-in layouts, including three blanks, plus those you save yourself.
4. **Ribbon customization and direct Outlook and Access connections.** Recipient lists can come from Excel,
   delimited text or vCard files.
5. **Objects of other programs, macros and picture acquisition.** Windows supports a single scan through WIA. Online picture search covers reusable JPEG and PNG images from Wikimedia Commons.

## Not proven

- **macOS.** The program is built and its tests run there by CI. Hands-on testing is still needed.
- **The packages.** The workflow that makes and tries them is new. [Releasing](releasing.md) says which it
  makes.
- **Publisher files of other versions.** Files saved by Publisher 2019 were compared with what it shows.
  None that another version saved was at hand.
- **Real printers.** Pages are handed to the system's printing; what came out of a printer was not
  checked.
- **A print shop's press.** Process colours, spot inks and separations look right in three PDF readers.
  No plates were made from them.
- **Mail programs.** Messages follow the standards and are read back by other software. How each mail
  program shows them was not checked.
- **Screen readers.** Automated tests inspect the accessibility tree for controls, page objects and the text caret.
  Reading and editing with specific screen readers still needs hands-on testing.
- **Very large publications.** There is no measured limit.

## Partly there

- The published Windows portable package has passed a
  [desktop smoke check](releasing.md#windows-desktop-smoke-check).
- PDF/A-2b was independently checked for the RGB and process-ink newsletter exports.
  [Validation steps](how-to/export-a-publication.md#validate-a-pdfa-export) describe the samples.
- Colour emoji stay RGB in a PDF made of process inks.
- RTF export writes custom tab stops. Pubcraft's RTF importer does not read them back.
- Double-clicking a `.pubx` in the macOS Finder starts Pubcraft without opening the file.
- Pubcraft writes messages for a mail program to send. It sends none itself.

## Behaves differently from Publisher

- The Event Postcard and Community Newsletter templates include sample recipients for trying a merge.
- Missing fonts are replaced by free ones as wide as the originals where there is one, so lines break in
  the same places but the letters look different.
- Publisher's shortcut where it has one, but not for everything: see
  [keyboard shortcuts](keyboard-shortcuts.md), and File > Options to change them.
