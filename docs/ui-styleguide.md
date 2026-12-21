# Desktop UI Style Guide

## Purpose

This style guide describes the look of Rust desktop applications with an egui user interface on Windows 11 and, where an application supports it, KDE Plasma.
It applies whether the application runs egui on eframe or on its own integration of winit and a renderer.
Cheatbox is the reference implementation; the rules are written so that they apply to other applications of the same kind, such as the Serilog Editor.

The style guide does not prescribe the language of the user interface; examples are in English.

The style guide covers design tokens, the theme, widgets, window types, interaction, feedback, language and formats, and platform integration.

## Principles

- User interface code contains no literal values for spacing, sizes, corner radii, font sizes or colours; it uses the tokens of the theme module.
- Every colour has exactly one meaning.
  A colour is never reused for something else because it happens to look right.
- The application follows the system's light or dark mode; every colour token has a value for both.
- Text meets a contrast ratio of at least 4.5:1 against its background (WCAG 2.1 AA), including muted text.

## Theme module

The tokens live in one module, `src/ui/theme.rs`, which depends on egui only, so that it can be copied into another application.
A separate crate is considered once a second application uses it.

- `theme::apply` is called once for every egui context, next to the installation of the system fonts; with eframe, in the creation context of the application.
  It writes the tokens into egui's style for both the light and the dark variant.
- The theme preference is the system's; if the system does not report its mode, the light variant is used, as on a default Windows installation.
- Code that needs a colour role egui does not know reads it from `theme::palette`, which returns the palette matching `Visuals::dark_mode`.
- Layout values that belong to one window, such as its size or the width of a column, stay named constants in that window's module.
  They are not tokens, but they follow the spacing scale where possible.

## Spacing

Spacing follows a 4 px grid; all values are logical pixels.

| Token | Value | Use |
|---|---|---|
| `XS` | 2 | Gap between rows of a dense list. |
| `S` | 4 | Vertical padding of list rows and buttons; gap between related elements, such as a field and its hint. |
| `M` | 8 | Horizontal padding of list rows, buttons and frames; horizontal gap between elements in a row. |
| `L` | 12 | Gap between form fields; gap before a group heading. |
| `XL` | 16 | Margin of regular windows and their panels. Borderless popups use `M`, so that they stay compact. |

Sizes:

| Token | Value | Use |
|---|---|---|
| `CONTROL_HEIGHT` | 24 | Minimum height of buttons, text fields and list rows. |
| `DIALOG_MAX_WIDTH` | 480 | Maximum width of the content of modal dialogs; longer text wraps. |

egui's own spacing is set from these tokens: `item_spacing` is `M` × `S`, `button_padding` is `M` × `S` and the height of `interact_size` is `CONTROL_HEIGHT`.

## Corner radii

| Token | Value | Use |
|---|---|---|
| `RADIUS_SMALL` | 4 | Controls: buttons, text fields, list rows, key caps. |
| `RADIUS_LARGE` | 8 | Surfaces above other content: borderless popup windows, menus, modal dialogs. |

Chips are pills: their radius is half their height.

## Typography

The user interface uses the system fonts: Segoe UI, Segoe UI Semibold (else Bold) and Cascadia Mono (else Consolas) on Windows, the fontconfig matches for `sans-serif`, `sans-serif:bold` and `monospace` on Linux.
egui's `strong` only changes the colour, so bold text needs its own font family; without a bold font it falls back to the regular one.
A font file is checked before it is handed to egui, because egui panics on data that is not a font; a font that fails the check is left out, and egui's built-in fonts take its place.

| Text style | Size | Use |
|---|---|---|
| `Body`, `Button` | 14 | Normal text, list rows, field contents, buttons. |
| `Monospace` | 13 | Commands, key caps, key notation. |
| `Small` | 12 | Hints below fields, secondary information in list rows. |
| `Section` (custom) | 14, bold family, `text` colour | Headings of sections in forms and settings pages. |
| `Group` (custom) | 12, bold family, `text` colour | Headings of groups in lists. |
| `Heading` | 18 | Window or page headings, if any. |

- Hierarchy comes from weight and colour, not from size alone.
  A heading is never weaker than the content below it.
- Muted text uses the `text_muted` colour, never a further reduced size or opacity.

## Colours

The accent is a fixed blue; the system accent colour is not used.

| Role | Dark | Light | Use |
|---|---|---|---|
| `surface` | `#202020` | `#F3F3F3` | Background of windows and panels. |
| `field` | `#2B2B2B` | `#FFFFFF` | Background of text fields, buttons, key caps and other controls. |
| `field_hover` | `#323232` | `#F9F9F9` | Background of a control under the pointer. |
| `border` | `#3D3D3D` | `#C8C8C8` | Outlines of controls, separators, the edge of borderless windows. |
| `text` | `#E6E6E6` | `#1A1A1A` | Normal text. |
| `text_muted` | `#A6A6A6` | `#5E5E5E` | Secondary text: hints, group context, placeholders of empty fields. |
| `accent` | `#2F6FB3` | `#0F6CBD` | The primary button, chips, outline of hovered controls. |
| `selection` | `#2F6FB3` | `#CCE4F7` | Selected list rows, selected text. |
| `on_selection` | `#FFFFFF` | `#0A4A85` | Text on `selection`; outline of the focused text field. |
| `on_accent` | `#FFFFFF` | `#FFFFFF` | Text and icons on `accent`. |
| `danger` | `#FF8A80` | `#C42B1C` | Errors, destructive actions, the recording indicator. |
| `highlight` | `#F0B04A` | `#995C00` | Highlighted parts of content, such as placeholders in commands. |

Contrast ratios of the text colours (WCAG 2.1), against `surface` and `field`:

| Pair | Dark | Light |
|---|---|---|
| `text` | 13.1 / 11.3 | 15.7 / 17.4 |
| `text_muted` | 6.7 / 5.8 | 5.8 / 6.5 |
| `danger` | 7.1 / 6.2 | 5.1 / 5.7 |
| `highlight` | 8.6 / 7.4 | 4.9 / 5.4 |
| `on_accent` on `accent` | 5.2 | 5.4 |
| `on_selection` on `selection` | 5.2 | 6.9 |
| `on_selection` on `field` (focus outline) | 14.2 | 9.0 |

`border` is decorative and has no contrast requirement; a control must not be recognisable by its border alone.

`selection` is separate from `accent` because egui uses one colour, the selection stroke, both for selected text and for the outline of a focused text field.
In the light variant a full accent fill would need white text, and a white focus outline is invisible on a white field; a light selection with dark blue text satisfies both.

In a selected list row, all text is drawn in `on_selection`, including muted and highlighted text, because these colours do not reach the required contrast on `selection`.
Elements with their own background, such as key caps, keep their colours.

### Mapping to egui

`theme::apply` writes the roles into egui's `Visuals` (egui 0.37):

| Role | `Visuals` fields |
|---|---|
| `surface` | `panel_fill`, `window_fill`, `faint_bg_color` |
| `field` | `extreme_bg_color`, `text_edit_bg_color`, `code_bg_color`, fill of inactive widgets |
| `field_hover` | Fill of hovered and active widgets |
| `border` | `window_stroke`, stroke of non-interactive and inactive widgets |
| `text` | Text colour of all widget states |
| `text_muted` | `weak_text_color` |
| `accent` | `hyperlink_color`, stroke of hovered and active widgets |
| `selection` | `selection.bg_fill` |
| `on_selection` | `selection.stroke` |
| `danger` | `error_fg_color` |

`on_accent` and `highlight` have no counterpart in egui and are read from `theme::palette`.
egui's `warn_fg_color` is not used by the application.

## Widgets

Reusable widgets live in one module, `src/ui/widgets.rs`, which depends on egui and the theme module only, so that it can be copied together with it.
Controls that only one application needs, such as the key capture control of Cheatbox, stay in that application and are built from these widgets.

General rules:

- A widget takes its spacing, sizes and colours from the tokens; callers do not adjust its look.
- Every input field is linked to its label with `labelled_by`, so that screen readers and tests built on the accessibility tree find it by its label.
- A state is never shown by colour alone.
  A list entry that failed to load, for example, has an icon or a text in addition to its colour, because in a selected row all text takes the selection's colour.

### Buttons

| Kind | Look | Use |
|---|---|---|
| Primary | Fill `accent`, text `on_accent` | The main action of a window or dialog, such as "Save" or "Start". At most one per window. |
| Normal | egui's button in the colours of the theme | All other actions, including actions that stop or cancel something without losing data. |
| Danger | Text `danger`, normal fill | Actions that destroy data or discard changes, such as "Delete", "Discard" or "Reload" over unsaved changes. A danger button always asks for confirmation first, unless it is itself the confirming button of a dialog. |

**Button bar**:

- The buttons that close a window or dialog are right-aligned, with the primary button first: `Save` `Close`, or `Delete` `Cancel` in a confirmation.
- Buttons that act on the content without closing the window, such as "Duplicate" or "Delete" in an edit window, are left-aligned.
- In a window, the button bar is a bottom panel with the window margin; in a dialog, it follows the content after a gap of `M`.

### Form fields

A form field consists of a label, the input control and, below it, an optional hint or error.

| Layout | Use |
|---|---|
| Label above | The default, for forms with long labels or wide fields, such as an edit window. The label is `Body` in `text`, the gap to the next field is `L`. |
| Label beside | Dense settings forms with short labels, such as the settings of a sink. Labels and fields form a two-column grid; the labels are left-aligned. |

- A hint is `Small` in `text_muted`, directly below the control.
- An error is `Small` in `danger`, directly below the control it refers to, and replaces the hint while it is shown.
  Errors that do not belong to one field, such as a failed save, appear in the place the feedback rules define.
- Fields that only apply while a checkbox is on are indented below that checkbox, with egui's indentation line, and are disabled while it is off.

### Text field with suggestions

A text field that accepts free text and offers known values, such as existing environments or categories.

- The list of suggestions opens below the field while typing and with `↓`; it shows the known values that match the text.
- `↑` and `↓` move through the list, `Enter` or `Tab` takes the selected value, `Esc` closes the list and keeps the text.
- The field looks like any text field; a separate "Choose…" button is not used.

### Chip

A small label for an active filter or context, shown in front of the field it applies to.

- Pill shape, fill `accent`, text `on_accent` in `Body`, inner margin `M` × `XS`.

### Key cap

A key of a keyboard shortcut.

- Fill `field`, outline `border`, radius `RADIUS_SMALL`, inner margin `S` × `XS`, text `Monospace` in `text`.
- Separators between keys, such as `+` or `,`, are plain `Monospace` text in `text_muted`.
- Key caps keep their colours in a selected row.
- The widget draws one key cap; which keys a shortcut consists of and how they are separated is up to the application.

### Lists

**List row**:

- Inner margin `M` × `S`, radius `RADIUS_SMALL`, height at least `CONTROL_HEIGHT`, gap between rows `XS`.
- A selected row is filled with `selection`, and all its text is `on_selection`; a row under the pointer is filled with `field_hover`.
- A row with several columns gives each column a fixed width and truncates text that does not fit with "…".
- A list with one column of plain text uses egui's selectable label, which follows the same rules through the theme.

**Group heading**:

- Text style `Group`, indented by `M` so that it lines up with the text of the rows.
- A gap of `L` separates a group from the previous one.

### Section heading

- Text style `Section`, followed by a gap of `M` to the first field.
- A gap of `XL` separates a section from the previous one.

### Table

A grid of rows with the same columns, such as log levels per logger.

- A header row names the columns; header labels are `Body` in `text_muted`.
- Column widths are named constants of the window; a column that holds text takes the remaining width.
- Rows are `CONTROL_HEIGHT` high.
- Buttons inside a row, such as adding or removing a row, are small buttons with a fixed width and a tooltip that says what they do.

### Confirmation dialog

A modal dialog that asks before a destructive action.

- The question names the object and the consequence, for example "Discard the unsaved changes?".
- The content is at most `DIALOG_MAX_WIDTH` wide, with an inner margin of `XL` × `L`; egui's default margin for modals is that of menus.
- Buttons, right-aligned: the confirming danger button, then "Cancel".
- `Esc`, `Enter` and a click outside the dialog cancel it; only a click on the danger button, or `Space` while it has the focus, confirms.

## Window types

An application uses the following kinds of operating system windows; dialogs are drawn inside a window.

### Main window

The window of an application that the user starts and works in, such as the Serilog Editor.

- Decorated and resizable, with a minimum size.
- Built from egui panels:
  - a top bar with input fields on the left and actions right-aligned;
  - optionally a list on the left, resizable by dragging, with a minimum width;
  - the content in the centre, with an empty state while nothing is selected;
  - optionally a status line at the bottom.
- Panels are separated by egui's separator lines; their inner margin is `XL` horizontally and `M` vertically.
- Closing the main window ends the application.

### Launcher popup

A window that appears on a global hotkey to do one thing quickly, such as Cheatbox's popup.

- Borderless, always on top, without a task bar entry, with a fixed size.
- A one-pixel outline in `border` and an inner margin of `M`.
- It has no title bar, so it shows the version right-aligned in the top row, `Small` in `text_muted`.
- Optionally a [status line](#status-line) at the bottom that shows the keys that apply at the moment.
- Centred on the active screen, or where the platform requires; on KDE under the mouse pointer.
- Closes on `Esc`, after its action and when it loses the focus.
- The application keeps running in the background, so that the popup appears without start-up delay.

### Secondary window

A regular window for a task opened from another window, such as Cheatbox's edit window.

- Decorated and resizable, with a minimum size.
- Opens centred on the window it was opened from; on Wayland the window manager places it.
- At most one per task; it is created when needed and destroyed when closed.
- A button bar at the bottom, following the [widget rules](#widgets).
- `Esc` closes it like its close button; with unsaved changes, both and the title bar's close button ask first.
- Closing it does not end the application.

### Dialogs

Dialogs are egui modals inside a window, not operating system windows.

- Confirmation dialog: see [widgets](#widgets).
- Message dialog: the message and an "OK" button; `Enter` and `Esc` close it.

### Rules for all windows

- The title is `Application – Context`, with an en dash, for example "Cheatbox – Edit".
  A window without a context, such as a main window, shows the application name only.
  The title of a main window adds the version, for example "Serilog Editor 2.0.0", so that it can be read off quickly on a customer's machine.
- Every window with a task bar entry shows the application icon in its title bar and in the task bar.
- A window becomes visible only after its first frame has been painted, so that it does not flash white.
- At its default size, a window shows its content without scrolling.
  Sizes and minimum sizes are named constants in logical pixels.
- The title bar follows the system's light or dark mode; egui leaves it to the operating system.
- On Linux, every kind of window has its own Wayland [app id](#app-id-and-desktop-entry), so that window rules can tell them apart.

## Interaction

### Keyboard

- Every action can be reached with the keyboard; the tab order follows the visual order.
- When a window opens, the focus is in its first useful field, such as the search field of a launcher popup.
- After an action, the focus is where the user continues; after duplicating an entry, for example, in its name.
- A button with a keyboard shortcut names it in its tooltip, for example "Save (Ctrl+S)".

| Key | Effect |
|---|---|
| `Esc` | Closes the topmost layer: first an open list, menu or list of suggestions, then a dialog, then a popup or secondary window. In a main window it does nothing else. In a field that applies its value immediately, it discards the input instead. |
| `Enter` | In a single-line field: takes the input. In a list: the default action of the selected row. In a confirmation dialog: cancels. |
| `↑`, `↓`, `Page Up`, `Page Down` | Move the selection in a list; the selected row stays visible. |
| `Ctrl+S` | Saves, in a window that saves explicitly. |

Application shortcuts use `Ctrl` (egui's `COMMAND`) and follow the platform's conventions, such as `Ctrl+N` for a new item and `Ctrl+E` for editing the selected one.

### Editing models

A window uses exactly one of two editing models, never a mix.

| Model | Behaviour |
|---|---|
| Explicit save | A "Save" button and `Ctrl+S` write the changes. Closing the window with unsaved changes asks first. Example: Cheatbox's edit window. |
| Immediate apply | Checkboxes and radio buttons take effect at once; a text field applies its value when it loses the focus or on `Enter`, and `Esc` discards the input. There is no "Save" button; the status line reports what was applied. Example: the Serilog Editor. |

### Mouse and pointer

- Interactive elements respond to the pointer by their hover state.
- The text cursor appears over text fields only: labels cannot be selected (`selectable_labels` is off, set by `theme::apply`).
  Over remote desktop connections, the inverted Windows text cursor is sometimes not shown at all.
- A click selects a list row; a double click triggers its default action, like `Enter`.
- An application that accepts dropped files accepts them anywhere in the window.

### Disabled controls

- A control that does not apply at the moment is disabled, not hidden, and its tooltip says why.
- Fields that depend on a choice are exchanged instead, such as the keys of a shortcut and the command of a command entry.

### Tooltips

- A tooltip is required where the label does not say everything:
  - on buttons that show an icon only;
  - on controls with a keyboard shortcut;
  - on disabled controls, saying why;
  - on technical terms.
- An application may add tooltips beyond these, for example for users who know them from a predecessor.
- Tooltips are shown on disabled controls as well.
- Tooltips appear after egui's default delay.
  An application may shorten it for a reason, such as the Serilog Editor, which shows them at once like its C# predecessor.

## Feedback

### Where feedback goes

| Scope | Place | Example |
|---|---|---|
| Field | Directly below the field, see [widgets](#widgets) | "Required" below an empty name |
| Window | Main window: the status line. Secondary window: above the button bar. Launcher popup: a message area at the bottom, above the status line if there is one. | A write error in Cheatbox's edit window |
| Blocking | A message or confirmation dialog | A file changed on disk while the Serilog Editor saved it |
| Element | At the element itself, never by colour alone | A file in a list that could not be loaded |

### Rules

- Success usually shows itself: a window closes, a list updates, a popup disappears after copying.
  An explicit success message appears only where the result is not visible, such as a value applied immediately; there are no toasts.
- A message stays until a newer one replaces it or its cause is resolved; nothing disappears after a timeout.
- A dialog appears where the user has to decide, such as reloading a changed file, or where an error would otherwise go unnoticed, such as a failed background search.
  An application may show errors of an action in a dialog as well as in the status line.
  Several dialogs are shown one after the other; an identical one only once.
- Messages are full sentences: what happened, naming the object, then the technical cause after a colon and, where possible, what to do.
  Example: "The entry could not be saved: firefox.toml changed on disk. Reopen it and try again."
- Errors in a status line or message area are drawn in `danger` and start with the error prefix of the [user interface language](#language-and-formats), so that they are recognisable without colour.

### Status line

- A main window and a launcher popup may have a status line; secondary windows have none.
- In a main window it shows the latest message in one line of `Body` text, preceded by the date and time in the format of the user interface language.
- In a launcher popup it shows the keys that apply at the moment in `Small`: each key in `text`, followed by its action in `text_muted`, with a gap of `XL` between the hints, for example "Enter Copy    Ctrl+E Edit    Esc Close"; errors stay in the message area above it.
- A text too long for the line is truncated with "…", and its tooltip shows the full text.

### Empty states

- An empty area shows a muted text, centred in the area, that says why it is empty and what to do.
  Examples: "No entries. Press Ctrl+N to add one.", "No matches for ‘git’."

### Operations in progress

An operation that takes noticeably long, about a second or more, shows that it is running:

- a status text, such as "Searching…", optionally with egui's spinner;
- controls that cannot be used meanwhile are disabled;
- the operation can be stopped.

## Language and formats

### Language

- An application has one user interface language, such as English for Cheatbox and German for the Serilog Editor.
- While it has one language, the visible texts are named constants at the top of their module.
- Once an application needs a second language, it uses `rust-i18n`, as Sinota does:
  - catalogues `locales/en.yml`, `locales/de.yml` and so on, registered with `i18n!("locales", fallback = "en")`, and texts looked up with `t!`;
  - the language comes from the configuration and is set once at start-up, never changed afterwards;
  - only the user interface is translated; error messages of the core, keys and symbols stay unchanged;
  - a test checks that every catalogue has exactly the keys of the English one;
  - tests pass the language explicitly, such as `t!(key, locale = "de")`, and never set the global one, so that they can run in parallel.

### Formats

Formats follow the user interface language, not the system's regional settings, so that a German user interface on an English Windows does not show English dates.
With several languages, the formats are part of the catalogues.

| | German | English (British) |
|---|---|---|
| Date and time | `13.11.2026 18:24:59` | `13/11/2026 18:24:59` |
| Quotation marks | „git“ | ‘git’ |
| Ellipsis | … (one character) | … (one character) |
| Error prefix | Fehler: | Error: |
| Key names in texts | `Strg`, `Umschalt`, `Entf` | `Ctrl`, `Shift`, `Del` |

Key names in data formats, such as the key notation of Cheatbox's data files, are not user interface text and do not change with the language.

## Platform integration

How an application presents itself to the operating system and behaves towards it.
Details that only concern one application, such as Cheatbox's KWin script, belong in its technical specification.

### Windows executable

- `build.rs` embeds the following with `winresource`:
  - the application icon;
  - `ProductName`, `FileDescription` and the version from `Cargo.toml`;
  - `CompanyName` and `LegalCopyright`, where the application has them.
- Every application embeds an application manifest with:
  - `asInvoker`, so that it never asks for administrator rights;
  - `PerMonitorV2` DPI awareness;
  - UTF-8 as the active code page;
  - `longPathAware`;
  - Common Controls 6, if the application uses native dialogs.
- Release builds use `windows_subsystem = "windows"`, so that no console window opens.
  An application with command line output attaches to the parent's console with `AttachConsole`.

### Application icon

- One SVG file is the source of the icon.
  A script renders it into an `.ico` file with the sizes 16 to 256 px; on Linux the SVG is installed as it is.
- On Windows and X11, the window icon is set at runtime from the embedded icon.
  On Wayland, the compositor takes it from the desktop entry only.

### App id and desktop entry

- The app id is a reverse-DNS name, such as `io.github.cheatbox.Cheatbox`.
  If the application owns a D-Bus name, the app id is the same.
- A secondary window with its own app id appends a suffix, such as `io.github.cheatbox.Cheatbox.Edit`.
- On Linux, every app id has a desktop entry `<app id>.desktop` with `Name`, `Icon` and `StartupWMClass` set to the app id, so that KDE can match windows, icon and name.
  Desktop entries for secondary windows add `NoDisplay=true`, so that they do not appear in the application menu.
- The icon is installed as `~/.local/share/icons/hicolor/scalable/apps/<app id>.svg`.

### Installation and storage locations

- An application is installed per user and never needs administrator or root rights:
  - on Windows, to `%LOCALAPPDATA%`, such as `%USERPROFILE%\AppData\Local\bin`;
  - on Linux, the executable to `~/.local/bin`, desktop entries to `~/.local/share/applications` and the icon as above.
- The installation script also installs the desktop entries and the icon.
- Configuration and data are stored per user under `dirs::config_dir()/<application>`, never next to the executable or under `Program Files`.

### Instances and autostart

- An application with a [launcher popup](#window-types) runs once per user session.
  A second start forwards its request, such as showing the popup, to the running instance and ends.
- An application with a main window may run several times.
- Autostart is set up by the user, not by the application:
  - on Windows, a shortcut in the Startup folder;
  - on KDE, `~/.config/autostart/<app id>.desktop`.

### Wayland limitations

- Wayland does not let an application do some things that window types need, such as registering a global hotkey, keeping a window on top or hiding and restoring it.
  On KDE, the application ships a KWin script for them and loads it at runtime over D-Bus.
- On other Wayland desktops, the application degrades in a predictable way: the user binds a desktop shortcut to a command such as `cheatbox show`, which forwards the request to the running instance.
