# Accessibility

## What works

- **Keyboard.** Every command on the ribbon can be reached with Alt and the letters shown
  ([how](docs/how-to/work-without-the-mouse.md)), and shortcuts can be changed.
- **Screen readers.** Buttons, tabs, menus, fields and dialogs expose their names and states. The
  accessibility tree also exposes pages, objects, and the text and caret of the story being edited.
- **Themes.** Two light and a dark one, whatever the colours of the page.
- **What you make.** The Design Checker reports pictures without a description. Right-to-left text is set and edited properly.
- **PDF.** Tagged PDF export can identify headings, lists, tables and pictures in the document structure.

## Limitations

- Objects can be moved and deleted by keyboard, but drawing one needs a pointer.
- The window does not follow the system's text size or high contrast setting.

Automated tests check the accessibility tree and PDF tags. Hands-on testing is still needed to
verify what specific screen readers announce and which editing workflows they support. If you try
Pubcraft with a screen reader, please
[tell us](https://github.com/AlienTechSoftware/pubcraft/issues) what stood in your way.
