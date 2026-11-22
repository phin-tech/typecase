# The Phin Tech look

How Phin Tech's apps look, as Red Pen set it: **islands**, rounded panels standing on the window's own colour, with
one accent saying where you are. It's choices made on top of gpui-kit's
[design guide](../gpui-kit-design-guides/references/design-guides.md), which still covers everything not here; where
the two differ, this is how the apps do it. The parts are `typecase::shell` (its section of Typecase's `README.md`),
and each rule below names the one that keeps it, so the look stays one source of truth: use the part rather than
copying its styles.

## Surfaces

Four surfaces, each a step from the next, and the theme gives each its colour. Text and muted text read at 4.5:1 on
every one of them in every bundled theme; Typecase's tests hold them to it.

| Surface | What's on it | Colour | Part |
| --- | --- | --- | --- |
| Window | The title bar, a sidebar, the gutters, the footer | `theme.sidebar` | `window_colour`, `window`, `title_bar` |
| Panel | What you work on: a list, a document, the Agent panel | `theme.background` | `panel` |
| Recessed | A list beside the panel's content, as the changed files are beside a diff | a step toward the window's | `recessed` |
| Card | Something to choose inside a panel, as the Agent panel's starters are | `theme.group_box` | none: `.bg(theme.group_box)` |

- The title bar is the window's colour with no line under it, so the sidebar and gutters run up into it
  (`title_bar`).
- A sidebar is the window itself, not another panel: no fill, no border, its rows straight on the window's colour.
- Each panel has one soft shadow (`shadow_sm`). The kit's guide keeps a base window flat; here the panels stand above
  the window, and the shadow says so. Nothing inside a panel gets a shadow except what floats over it.
- A recessed list meets the content with a `hairline` on that one side, never a box round it.

## Layout

- Under the title bar, `columns` holds the panels with the `GUTTER` (6 points) between them and round them, but not
  above, where the title bar is margin enough. Give it `Lead::Sidebar` when a sidebar is on the left, which is its own
  margin, and `Lead::Panel` when a panel is.
- A panel's width is in rems, kept when the person drags its edge; the main one takes the rest with `flex_1`.
- A window too narrow for everything gives way in a fixed order (the sidebar first, then the least needed panel)
  rather than squeezing every panel. Escape brings back what gave way.
- Panel corners are `panel_radius`, a step softer than the theme's large radius, so controls inside read as nested
  in them. Something rounded inside a panel uses the theme's radii (`radius`, `radius_lg`), never a number of its own.

## Where you are

The accent (`theme.primary`) means "here": what has the keys, the tab showing, the place chosen. It means nothing
else, so it isn't used for decoration or for status.

- The panel with the keys is outlined in `active_outline`. Every other panel keeps the theme's border. Ask the
  part that holds the keys, as `AgentPanel::has_focus`, rather than guessing from the last click.
- Tabs and a row of choices are `chip`s: the one showing filled softly in the accent and outlined in it, the rest
  only their words until the pointer is over them.
- Switching what a panel shows (Description, Changes, Checks) is gpui-kit's `TabBar` with `.underline()` across the
  panel's top, each with its icon, and a `count` where there's a number worth knowing before choosing it.
- A sidebar's places are `sidebar_row`s: the one shown in the list's selection colour, its icon in the accent.

## Saying the state of things

State is shown in form as well as words, so it's seen at a glance, and in the status colours, never the accent.

- What may stop something, or needs attention, is a `badge`: an outlined `Tag` in the danger, warning or secondary
  colour, round, with an icon and a few words (Merge conflicts, Draft, Open 41 days). Outlined, as a filled one leaves
  its words the colour of the fill.
- Labels someone else coloured, such as a Forge's, are `label_chip`s: neutral with a dot of their colour. Their colour
  is data, so it's kept, but small, so a row of them doesn't outshout the title.
- Names from code in running text (branches, paths, commits) are `code_chip`s, monospaced and cut short, with a ghost
  copy button beside one worth copying.
- Monospace is for code and names from code only.

## Floating

Something over a panel (the Agent panel floating, a tour's card) sits in `floating`, `FLOAT_INSET` in from the
panel's edges so it reads as over it, with a shadow of its own. It can be dragged by its header, and a
double click there puts it back. Hidden, it leaves something small in the panel's `corner`, as the Agent panel's
`pill`, to bring it back.

## The footer

What the app says about itself (refreshed, refreshing, how many hidden, what failed) is a `Footer` at the foot of the
sidebar, or of the window without one: a short line each, wrapping rather than cut off, with a spinner beside the
first while it's a wait, and errors after them in the danger colour. Each line says what happened and, where there's
one, the key that undoes it: `3 hidden · u to undo`.

## Empty and waiting

- Something being fetched for the first time shows gpui-kit `Skeleton`s shaped like what's coming. Something being
  asked again keeps what it had, with a small spinner beside it.
- Nothing to show is gpui-kit's `Empty`, centred in the panel, saying what would be here and offering the next thing
  to do as buttons (Check Again, Open in Browser).
- An empty conversation offers the app's commands as cards to start from.

## Words

Words are the apps' own voice, in sentences, from the person's side: `Refreshed 2 min ago`, `Copy the Branch Name`,
`The checks couldn't be had`. Menu items and buttons are title case; everything else is a sentence. Every word shown
goes through the app's translations (`t!`).

## Checking it

Done when the change is looked at with `just shot` (or the app's own) in light and dark, at the window's real size,
in Typecase's themes and in Nightbrew Cove, where a panel near black shows what a light-only check misses. A
colour of the app's own is checked with `theme::contrast`, and its themes with `theme::check`.
