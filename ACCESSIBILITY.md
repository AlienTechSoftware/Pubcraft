# Accessibility

## What works

- **Keyboard.** Every command on the ribbon can be reached with Alt and the letters shown
  ([how](docs/how-to/work-without-the-mouse.md)), and shortcuts can be changed. Text boxes and rectangles can be placed, moved and sized by keyboard.
- **Screen readers.** Buttons, tabs, menus, fields and dialogs expose their names and states. The
  accessibility tree also exposes pages, objects, and the text and caret of the story being edited.
- **Themes.** Two light and a dark one, whatever the colours of the page. The app follows the desktop high-contrast setting on Windows, macOS and Linux where it can detect it.
- **Interface scale.** Choose 100% to 200% in **File > Options**. System default reads the Windows text size or GNOME text scaling factor at launch, within that range. Document zoom has its own controls.
- **What you make.** The Design Checker reports pictures without a description. Right-to-left text is set and edited properly.
- **PDF.** Tagged PDF export can identify headings, lists, tables and pictures in the document structure.

## Limitations

- Freehand drawing and custom paths require a pointer.
- Automatic text sizing has platform support on Windows and GNOME. Desktop text size changes take effect after restarting Pubcraft.

Automated tests check the accessibility tree and PDF tags. Hands-on testing is still needed to
verify what specific screen readers announce and which editing workflows they support. If you try
Pubcraft with a screen reader, please
[tell us](https://github.com/AlienTechSoftware/pubcraft/issues) what stood in your way.
