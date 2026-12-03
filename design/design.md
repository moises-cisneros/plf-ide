# PLF IDE design system

**Design version 0.1** · Status: specification. The 0.1.0 window still uses the
stock GPUI Kit dark theme; these tokens are applied in release 0.3.0
([roadmap](../docs/roadmap.md)).

## Rules

1. Code first: the editor gets the most space and the highest contrast.
2. No raw values in views. Use a token; if none fits, add it here first.
3. Color never carries meaning alone: pair it with a label or symbol.
4. Every action is reachable from the keyboard and shows its shortcut.
5. One primary button per toolbar or dialog.

## Color tokens (dark)

| Token | Value | Use |
| --- | --- | --- |
| `color.bg.base` | `#16141F` | Window and editor background |
| `color.bg.surface` | `#1E1B2A` | Toolbar, explorer, panels, status bar |
| `color.bg.raised` | `#2A2639` | Hover, active tab, dialogs |
| `color.border` | `#363149` | Dividers |
| `color.text.primary` | `#E8E6F0` | Code and main text |
| `color.text.muted` | `#A5A1B8` | Hints, paths, empty states |
| `color.accent` | `#A78BFA` | Focus ring, active marker, links |
| `color.accent.fill` | `#6D4AD8` | Primary button background, white text |
| `color.danger` | `#F87171` | Errors |
| `color.danger.fill` | `#B91C1C` | Stop and delete buttons, white text |
| `color.warning` | `#FBBF24` | Warnings, unsaved marker |
| `color.success` | `#4ADE80` | Successful build or run |
| `color.info` | `#60A5FA` | Neutral notices |

Text colors reach at least 5.2:1 on all three backgrounds, and white text at
least 5.8:1 on both fills (WCAG AA). Borders are decorative only. A light theme
is not defined yet.

## Typography

| Token | Family | Size | Weight | Use |
| --- | --- | --- | --- | --- |
| `font.ui` | System UI (Segoe UI) | 14 px | 400 | Controls, tree, tabs |
| `font.ui.strong` | System UI | 14 px | 700 | Project name, headings |
| `font.ui.small` | System UI | 12 px | 400 | Status bar |
| `font.code` | Consolas | 14 px | 400 | Editor, output, GHC messages |

Line height for output rows is 18 px.

## Spacing, shape and motion

| Token | Value | Use |
| --- | --- | --- |
| `space.1` | 4 px | Gap between buttons, compact padding |
| `space.2` | 8 px | Row and panel padding |
| `space.3` | 12 px | Tab horizontal padding |
| `space.4` | 16 px | Empty states, dialog padding, status gaps |
| `space.6` | 24 px | Separation between dialog sections |
| `indent.tree` | 14 px | Per tree level, after a `space.2` base |
| `radius.sm` | 4 px | Buttons, inputs, rows |
| `radius.md` | 8 px | Dialogs, popovers |
| `border.width` | 1 px | All dividers |
| `motion.fast` | 120 ms | Hover and selection; nothing else animates |

## Layout

```text
+--------------------------------------------------------+
| Toolbar                                                |
+-----------+--------------------------------------------+
| Explorer  | Tab strip                                  |
|           | Editor                                     |
|           +--------------------------------------------+
|           | Bottom panel: Problems | Output | GHCi     |
+-----------+--------------------------------------------+
| Status bar                                             |
+--------------------------------------------------------+
```

| Region | Default | Range |
| --- | --- | --- |
| Window | 1200 x 780 | resizable |
| Explorer width | 260 px | 160-600 px |
| Bottom panel height | 260 px | 100-600 px |
| Expression box width | 280 px | fixed |

The GHCi tab is planned for 0.4.0.

## Reusable components

Names are the intended Rust items in `crates/app/src/ui/` (created in 0.3.0).
"Today" is where the behavior lives now.

| Component | Variants | States | Today |
| --- | --- | --- | --- |
| `ToolbarButton` | default, primary, danger, ghost | hover, focus, disabled | `Ide::button` |
| `Toolbar` | main, explorer, panel actions | wraps on narrow widths | `Ide::toolbar` |
| `Tab` | editor | active, dirty, hover | `Ide::tab_strip` |
| `PanelSwitcher` | with or without count | selected | `Ide::panel_button` |
| `TreeRow` | folder, file | expanded, selected | `Ide::explorer` |
| `DiagnosticRow` | error, warning | hover | `Ide::problems` |
| `OutputView` | program, GHCi | auto-scroll | `Ide::console_view` |
| `InputBar` | program input, GHCi prompt | disabled when idle | `Ide::console_view` |
| `EmptyState` | editor, problems | - | inline in views |
| `StatusBar` | message and cursor position | - | `Ide::status_bar` |

### Component contract

- Take data and callbacks as arguments; never read files or run processes.
- Read colors and sizes from tokens only.
- Show the shortcut in the tooltip when the action has one.

## Writing in the interface

- English, sentence case: "New file", not "New File".
- Buttons are verbs. Errors say what happened and what to do next.
- Empty states name the next action and its shortcut.

## Changing the design

1. Edit this file and bump the design version (minor for new tokens or
   components, major when existing ones change meaning).
2. Add a line under "Design" in [`CHANGELOG.md`](../CHANGELOG.md).
3. Update the code in the same pull request, or note the target release.
