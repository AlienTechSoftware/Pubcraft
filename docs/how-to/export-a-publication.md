# Export a PDF, Word, XPS or PostScript file

Open **File > Export**, then choose the file type.

- **PDF** preserves the page layout and includes structural tags for ordinary page exports. Choose
  **For keeping (PDF/A)** for an archival copy, or **Lock with a password** for a regular PDF.
  Set **To open it** to require a password when someone opens the file. A separate password in
  **To change it** enables the printing and copying restrictions.
- **Word Document** exports editable text and tables for a word processor.
- **XPS Document** exports fixed-layout pages for an XPS viewer or printer.
- **PostScript** exports fixed-layout pages for a PostScript printer or print shop.

For imposed sheets, colour separations and bleed, see [Send it to a print shop](send-to-a-print-shop.md).

## Validate a PDF/A export

To repeat the PDF/A-2b check, create a newsletter with an embedded transparent image and export it in
both colour modes. Run these commands from the source checkout with Pubcraft CLI and
[veraPDF](https://docs.verapdf.org/cli/) on your path.

```text
pubcraft-cli new newsletter newsletter.pubx
pubcraft-cli run newsletter.pubx insert.picture path=assets/app-icon/pubcraft-256.png x=1in y=1in width=0.65in height=0.65in --save-as newsletter-with-image.pubx
pubcraft-cli export newsletter.pubx newsletter-rgb.pdf archive=true
pubcraft-cli export newsletter.pubx newsletter-process.pdf archive=true inks=process
pubcraft-cli export newsletter-with-image.pubx newsletter-with-image-rgb.pdf archive=true
pubcraft-cli export newsletter-with-image.pubx newsletter-with-image-process.pdf archive=true inks=process
verapdf --flavour 2b --format text newsletter-rgb.pdf newsletter-process.pdf newsletter-with-image-rgb.pdf newsletter-with-image-process.pdf
```

All four files passed veraPDF 1.30.4 on Windows x64. These samples cover a multi-page publication
with embedded fonts, plus RGB and process-ink exports of a transparent raster image.
