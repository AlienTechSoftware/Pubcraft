# Themes and colours

**The window** has three looks, under View > Colour Theme or File > Options: Pubcraft Teal, Classic Light
Gray and Dark Studio. A theme changes the window, never the page. They are in `src/theme.rs`; a new one
is an entry in `AppTheme` and its colours, and the smoke test draws every File page in it.

**The publication** has a colour scheme of seven colours and a font scheme of two fonts, under Page
Design. Text, shapes and tables that use *Primary* or *Accent 1* follow when the scheme changes; those
given a colour of their own keep it. Make your own at the end of the Colours and Fonts menus. The ready
ones are in `crates/core/src/model.rs`.
