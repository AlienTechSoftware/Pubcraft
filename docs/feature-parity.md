# Feature parity with Microsoft Publisher

What Publisher does and how far Pubcraft does it. **Yes** means it works in the window and the test
named proves the part a test can prove; `cargo xtask docs` checks that the tests exist. **Partly** says
what is missing. **No** means no.

## Publications and files

| Feature | Pubcraft | Tests |
|---|---|---|
| Open and save publications, recover after a crash | Yes, in Pubcraft's own `.pubx` | `saving_and_opening_brings_everything_back`, `damaged_files_are_put_right` |
| Files of earlier versions | Yes | `version_0_1_files_open_with_everything_in_them` |
| **Open Publisher's `.pub` files** | Partly. Imports pages, masters, text, shapes, pictures, tables, groups, WordArt and picture backgrounds from Publisher 2019 files. [Import gaps](pub-format.md#what-is-not-read) | `words_come_with_their_looks`, `shapes_have_their_form_colour_and_line`, `tables_keep_cells_sizes_and_merges`, `pages_pictures_and_masters_are_there`, `pictures_behind_pages_are_shown`, `damaged_files_do_no_harm` |
| Save as `.pub` | No | |
| Templates | Partly. 21 built-in layouts, including three blanks, plus user templates | `every_template_renders_with_ink_on_it`, `every_template_passes_integrity_roundtrip_recolor_and_overflow_checks`, `new_templates_preview_and_open_from_backstage_and_page_design` |
| Change template | Yes | `changing_the_template_loses_nothing` |
| Page sizes: paper, envelopes, labels, cards, posters, your own | Yes | `every_page_size_can_be_used` |
| Pages: insert, duplicate, move, rename, delete, two-page spreads | Yes | `page_operations_and_table_mutations`, `spreads_pair_pages_as_a_bound_book_does` |
| Sections, with page numbers of their own | Yes | `sections_number_their_pages`, `sections_fold_and_the_selection_is_kept_as_a_block` |
| Master pages, headers and footers, page numbers, date and time | Yes | `page_numbers_come_out_on_every_page`, `master_objects_are_the_active_ones_in_master_view` |
| Localized dates, times and monthly calendars | Partly. Inserted dates and calendar blocks support six locales, including locale-specific weekday order. Calendar templates use their supplied labels | `updating_dates_and_times_keep_their_inserted_locale`, `localized_calendar_rotates_the_weekdays_and_the_dates_together`, `inserting_dates_and_calendars_uses_the_chosen_language` |
| Business information sets | Yes: new publications start with the first | `codes_resolve_and_keep_their_formatting` |
| Earlier versions of a saved file | Yes (Publisher leaves it to OneDrive) | `what_a_save_replaces_is_kept_up_to_a_number` |
| Undo and redo of everything | Yes | `every_command_runs_and_can_be_undone`, `undo_survives_whatever_is_selected` |
| Updates from GitHub: a check on opening, File > Options > Updates > Check Now | Partly. A newer release is offered, downloaded, checked against its SHA-256 and put in place when Pubcraft closes: the MSI or portable folder on Windows, the AppImage on Linux, the app on macOS; a deb or rpm goes to the system's installer. The scripts that do it are tested; a real update from one release to the next has not been tried yet | `a_release_answer_gives_its_version_and_files`, `each_install_gets_its_own_file`, `the_install_kind_follows_where_pubcraft_runs_from`, `paths_in_scripts_keep_spaces_quotes_and_percent_signs`, `a_check_without_the_network_answers_at_once` |

## Text

| Feature | Pubcraft | Tests |
|---|---|---|
| Mixed fonts, sizes, colours and styles in one box | Yes | `formatting_splits_and_joins_spans` |
| Font dialog: capitals, super- and subscript, spacing, scaling, highlight | Yes | `superscript_caps_and_tracking` |
| Shadow, outline, engrave and emboss | Yes | `rich_text_prints_as_it_looks` |
| Ligatures, stylistic sets, number styles | Partly. Controls use the OpenType features available in the selected font | `letters_change_with_what_is_asked_of_the_font`, `every_text_option_can_be_scripted` |
| Underline styles | Yes | `every_underline_is_drawn_its_own_way`, `every_underline_and_letter_form_is_read` |
| Alignment, indents, spacing, line spacing | Yes | `alignment_places_lines`, `justified_lines_reach_both_edges_except_the_last` |
| Bullets and numbering | Yes | `numbered_lists_count_and_bullets_hang`, `lists_end_with_an_empty_item` |
| Tab stops: left, centred, right and decimal, with leaders | Yes | `tabs_go_to_their_own_stops`, `tab_stops_are_written_in_words` |
| Baseline guides, and text aligned to them | Yes | `lines_stand_on_the_baseline_guides` |
| Linked boxes | Yes | `linked_boxes_share_one_story`, `linking_and_unlinking_stories`, `break_link_is_available_from_the_last_box_and_is_undoable` |
| Columns, margins, vertical alignment, direction | Yes | `columns_fill_one_after_the_other`, `vertical_alignment_moves_text_down` |
| Text fit: shrink, best fit, grow the box | Yes | `shrink_on_overflow_and_best_fit_fill_the_box` |
| Drop caps | Yes | `drop_capital_pushes_the_first_lines_aside` |
| Hyphenation and languages within a story | Partly. Hyphenation uses the language of each passage where there are rules. Spell checking depends on installed dictionaries and the bundled English dictionary | `words_are_divided_by_the_rules_of_their_language`, `every_language_listed_has_hyphenation_rules`, `codes_are_not_checked_and_offsets_are_bytes` |
| Text around objects | Yes. Square, tight, through, top and bottom, individual sides and movable wrap points | `text_keeps_to_the_chosen_side`, `text_goes_into_the_hollows_of_an_object`, `text_keeps_to_the_wrap_points`, `text_wraps_only_around_objects_in_front` |
| Objects anchored in text | Yes. On the line or beside the passage | `an_object_on_the_line_makes_room_for_itself`, `an_object_beside_the_text_takes_the_edge`, `objects_in_text_stay_at_their_letter` |
| Styles | Yes | `styles_use_the_publications_fonts_and_colours` |
| Format painter | Yes | `the_brush_keeps_the_shape_and_its_words` |
| Find and replace | Yes | `find_and_replace_everywhere` |
| Spelling | Yes, with the computer's dictionaries or a built-in English list | `codes_are_not_checked_and_offsets_are_bytes` |
| Thesaurus | Yes, where the computer has one (MyThes) | |
| Translation and research | Partly. Online English dictionary lookup and translation of selected passages between the six interface languages | `dictionary_opens_from_the_keyboard_and_keeps_the_page_editable`, `dictionary_distinguishes_no_entry_from_a_provider_failure`, `translation_preview_replaces_only_the_selection_as_one_undo_step` |
| Right-to-left text | Yes | `right_to_left_text_is_set_from_the_right` |
| Symbols, hyperlinks, bookmarks | Yes | `links_and_bookmarks_are_live_and_unsafe_ones_are_not` |
| Insert Word, RTF and text files | Yes | `word_documents_bring_lists_tables_and_styles`, `rtf_keeps_its_formatting`, `plain_text_in_any_encoding` |

## Objects

| Feature | Pubcraft | Tests |
|---|---|---|
| AutoShapes with yellow handles, and text in them | Yes | `every_autoshape_draws_something`, `yellow_handles_follow_the_pointer`, `shapes_take_text_and_lose_it_when_left_empty` |
| Curves, freeforms and scribbles, and editing their points | Yes | `pens_draw_and_points_move`, `a_curve_goes_through_the_points_it_was_drawn_with` |
| Connectors that follow what they join | Yes: straight, elbow and curved | `connectors_join_objects_and_follow_them`, `elbows_turn_at_right_angles_and_leave_the_right_way` |
| Gradient, pattern, texture and picture fills | Yes | `shapes_fills_and_effects_print_as_they_look`, `every_texture_is_its_own_and_meets_itself_at_the_edges`, `every_look_in_the_menus_can_be_picked_and_undone` |
| Outlines, dashes, arrows | Yes | `shapes_fills_and_effects_print_as_they_look` |
| Shadow, glow, reflection | Yes | `shadows_are_soft_and_one_colour` |
| Bevel and 3-D | Yes. Bevel, depth, lighting and perspective controls | `a_bevel_is_light_towards_the_light_and_dark_away_from_it`, `seen_from_nearby_the_far_side_is_smaller`, `every_look_in_the_menus_can_be_picked_and_undone` |
| Pictures: insert, paste, drop, change, swap, placeholders | Yes: PNG, JPEG, GIF, BMP, TIFF, WebP, EMF, WMF, CGM, PICT. EPS is drawn, or shows its preview | `large_pictures_fit_the_page`, `metafiles_are_drawings_with_a_size`, `an_eps_file_is_drawn_or_shows_its_preview`, `empty_picture_frames_show_on_screen_only` |
| Crop, crop to shape, fit and fill | Yes | `cropping_keeps_what_is_left_in_place`, `impossible_crops_leave_something` |
| Brightness, contrast, recolour, transparent colour, compress, reset | Yes | `brightness_contrast_and_transparent_colour`, `crop_and_recolour`, `compressing_shrinks_to_the_printed_size` |
| Picture styles and captions | Yes | `every_ribbon_button_can_be_pressed` |
| Online pictures | Partly. JPEG and PNG from Wikimedia Commons with supported licenses and stored credit | `online_pictures_opens_without_inserting_a_picture`, `accepts_attributed_commons_files_and_rejects_unsafe_sources`, `picture_credit_follows_the_inserted_image_through_save_and_undo` |
| Scanner | Partly. Single-image Windows acquisition through WIA | `scanner_command_opens_only_on_windows`, `scanner_distinguishes_a_mock_scan_cancel_and_no_device` |
| WordArt | Yes | `every_wordart_warp_fills_its_box`, `word_art_styles_all_draw` |
| Building blocks: page parts, calendars, borders, advertisements | Yes, and your own | `every_part_draws_on_the_page`, `a_kept_block_comes_back_the_same`, `calendars_start_on_the_right_weekday` |
| BorderArt | Partly. Built-in borders and custom picture borders. Publisher's full gallery is absent | `shapes_fills_and_effects_print_as_they_look`, `every_look_in_the_menus_can_be_picked_and_undone` |
| QR codes | Yes (not in Publisher) | `qr_codes_hold_their_text` |
| Objects of other programs (OLE) | No | |

## Tables

| Feature | Pubcraft | Tests |
|---|---|---|
| Insert, type in, tab through | Yes | `tables_edit_cell_by_cell` |
| Rows and columns: insert, delete, resize | Yes | `table_rows_and_columns_carry_their_formatting`, `table_cells_and_borders` |
| Merge, split, diagonals | Yes | `merging_grows_over_partly_covered_cells_and_splits_back` |
| Designs, fills, borders | Yes | `table_designs_apply_and_clear` |
| Paste from a spreadsheet | Yes | `spreadsheet_cells_paste_into_a_growing_table` |

## Arranging and design

| Feature | Pubcraft | Tests |
|---|---|---|
| Order, group, align, distribute, rotate, flip | Yes | `groups_move_turn_and_stack_together`, `aligning_and_spacing`, `flipping_twice_changes_nothing` |
| Layout guides, ruler guides, snapping | Yes | `snapping_picks_the_nearest_line` |
| Margins, orientation, backgrounds | Yes. Picture backgrounds can fill, stretch or tile across a page | `every_ribbon_button_can_be_pressed`, `a_picture_goes_behind_the_page_from_the_window` |
| Colour schemes and your own | Yes | `colour_schemes_replace_only_their_own_colours` |
| Font schemes | Yes | `styles_use_the_publications_fonts_and_colours` |
| Scratch area, rulers, page navigation, Graphics Manager | Yes | `every_file_page_draws_in_every_theme` |
| Design Checker | Yes: text that does not fit, objects off the page, coarse or stretched pictures, empty frames | `overflow_is_found_and_fixed`, `objects_off_the_page_come_back`, `coarse_and_stretched_pictures_are_reported` |

## Mailings

| Feature | Pubcraft | Tests |
|---|---|---|
| Recipients: typed, CSV, Excel and vCard | Partly. Direct Outlook and Access connections are missing | `lists_from_csv`, `numbers_and_dates_read_as_written`, `vcard_contacts_are_merge_recipients`, `dropping_a_vcard_opens_the_recipient_list` |
| Sort, filter, duplicates | Yes | `filters_sorting_and_duplicates` |
| Fields, address block, greeting line, preview | Yes | `fields_match_by_meaning_not_spelling`, `preview_steps_over_excluded_rows` |
| Merge to the printer, PDF or a new publication | Yes | `merges_print_each_included_record`, `merging_to_a_new_publication_fills_in_every_record` |
| Catalog merge | Yes | `catalog_pages_repeat_the_entry` |
| Picture fields | Yes | `recipients_get_their_own_pictures_and_messages` |
| Email and email merge | Partly: writes message files that your mail program opens and sends | `every_recipient_with_an_address_gets_a_message`, `nothing_typed_can_add_headers` |

## Printing and sharing

| Feature | Pubcraft | Tests |
|---|---|---|
| Print with a preview, copies, two-sided | Yes | `every_file_page_draws_in_every_theme` |
| Booklets, several pages or copies on a sheet, tiled posters | Yes | `booklets_fold_in_order`, `business_cards_fill_a_sheet`, `tiles_cover_the_whole_page` |
| Crop marks and bleed, shades of grey | Yes | `crop_marks_grow_the_sheet_and_stay_off_the_page`, `grayscale_leaves_no_colour` |
| CMYK, spot colours, separations | Yes. On one printing condition, coated paper (FOGRA39); no PANTONE names, as they are not free | `process_colours_look_the_same_and_keep_black_text_black`, `a_spot_colour_gets_a_plate_of_its_own`, `everything_can_be_printed_with_every_kind_of_ink` |
| PDF with embedded fonts, links and bookmarks | Yes. Includes tagged PDF, PDF/A-2b and password protection for regular PDFs | `every_template_prints_as_it_looks`, `a_pdf_can_be_made_for_a_press`, `a_screen_reader_hears_headings_lists_tables_and_pictures`, `a_locked_pdf_opens_with_its_password_only` |
| XPS and PostScript | Yes | `an_xps_document_holds_pages_fonts_and_words`, `postscript_draws_the_pages` |
| Pictures of pages | Yes: PNG, JPEG, TIFF, BMP, GIF | `pictures_have_the_right_size_and_resolution` |
| Web page | Yes, one file | `web_pages_hold_their_text_safely` |
| Word, RTF and text | Yes, the text and tables | `word_export_comes_back_with_its_formatting` |
| Pack and Go | Yes | `the_package_holds_what_a_printer_needs` |

## The program

| Feature | Pubcraft | Tests |
|---|---|---|
| Ribbon, contextual tabs, File screen, shortcuts | Yes | `every_tab_draws_for_every_kind_of_object`, `every_command_is_unique_with_shortcuts_that_parse` |
| Key tips (Alt, then letters) | Yes. On a Mac with F10 only, as Option types letters | `alt_marks_the_ribbon_and_its_letters_press_it`, `f10_marks_the_ribbon_on_every_system` |
| Customising shortcuts and the quick access bar | Yes | `shortcuts_can_be_changed` |
| Customising the ribbon | No | |
| Automation | Yes, its own: command line, control channel, MCP server | `a_publication_is_made_changed_and_exported_in_a_shell`, `scripts_reach_the_window`, `a_card_is_made_looked_at_and_saved_through_the_tools` |
| Screen readers | Partly. Controls and page objects are exposed, including the text and caret in an edited story. Use with individual screen readers still needs checking | `a_screen_reader_is_told_what_is_on_the_page` |
| Ribbon customization | Partly. Reorder standard tabs, hide optional tabs, and add existing commands to a Home group | `ribbon_preferences_keep_visible_tabs_and_custom_commands_keyboard_accessible` |
| Languages of the interface | Partly: English, German, Spanish, French, Brazilian Portuguese and Simplified Chinese. No native speaker has checked the translations | `every_word_on_the_screen_can_be_translated`, `every_catalog_can_be_read_and_has_the_same_texts` |
| Macros (VBA), COM add-ins | No | |
