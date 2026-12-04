# Using brain-swap

This guide assumes you installed the binary, and optionally the Claude Code pack and the herdr key (see the [README](../README.md#install)).

## The daily loop

1. Start a task in a Claude Code session and create a card for it with `/bs-card`. The session is now linked to the card.
2. Before you leave the session, run `/bs-park`. It saves a switch note on the card: Doing, Next, Watch out.
3. When you come back, run `/bs-back`. It prints the note, so you know where you were before you read anything else.
4. Open the board (`brain-swap` with no arguments, or the herdr key) to see all cards and their latest notes.
5. On the board, press `r` on a card to jump to its Claude Code session in herdr. When the session has ended, `r` can resume it in a new pane (see [Resuming a session](#resuming-a-session)). `enter` opens the card.

Claude never runs these commands on its own. You type them.

## Claude Code commands

### /bs-card

Creates a card for the task and links this session to it.

```
/bs-card fix the login redirect
```

Claude picks the template that fits (Feature, Bug, Research or Chore) and fills its fields from the conversation. To pick the template yourself, start with its name and a colon, or end with `as a <template>`:

```
/bs-card feature: export the board as CSV
/bs-card timeout on export as a bug
```

The card goes to your default board. Add `on home` or `on personal` to use another board:

```
/bs-card buy paint for the fence on home
```

With no words, Claude takes the task from the conversation.

### /bs-park

Saves a switch note on this session's card before you leave.

```
/bs-park
```

With no words, Claude drafts all three parts from the conversation and the note is marked `auto`. A note stays marked `auto` unless you wrote all three parts yourself.

Give your own words with the labels `doing:`, `next:` and `watch out:` (or `watch:`). Claude keeps your words as typed and drafts only the parts you left out:

```
/bs-park next: rerun the migration test, watch out: staging uses another host
```

Words before the first label are Doing. Labels are matched literally, so a misspelled label is not recognised. A label without a colon counts only at the start or right after a comma.

The reply is one line, for example `parked to W-1: Fix login redirect`.

### /bs-back

Run it when you return to a session.

```
/bs-back
```

If the latest note is current, it just prints it:

```
W-1 Fix login redirect (note 2 h old)
Doing: tracing the redirect
Next: add a test for the callback
Watch out: staging uses a different host
```

If there is no note yet, or the conversation went on after the last park, Claude writes a catch-up note from the conversation, saves it (marked `auto`) and prints it. A fresh conversation (a new session or after `/clear`) counts as current, so `/bs-back` just prints the note. When Claude is unsure, it treats the note as stale.

### /bs-link

Links this session to an existing card and prints its latest note. Use it when you continue a card in a new session.

```
/bs-link W-12
```

With no ID it shows the picker below.

### The picker

After `/clear`, or in a new session, the session is not linked to a card yet. `/bs-park`, `/bs-back` and `/bs-link` then show a numbered list of the open cards, best guess first. Inside herdr the card of this pane comes first, marked `linked here`:

```
open cards on work, best guess first:
1. W-1 Fix login redirect [Doing] 2 h, linked here: add a test for the callback
2. W-2 Timeout on export [Todo] no note
o. other board: home, personal
```

Answer with a number, a card ID such as `W-2`, or `o` to pick a card on another board.

### Moving a card

After any of these commands you can ask Claude in plain words to move the card, for example "move it to Done". It runs `brain-swap move <ID> <column>`.

## The same loop with the CLI alone

Everything works without Claude Code and without herdr. Cards are on the default board unless you add `--board <name>`.

Create a card, optionally from a template:

```sh
brain-swap new Fix login redirect
brain-swap new --template Bug Timeout on export
brain-swap --board home new Buy paint
```

Each prints a line such as `created W-1: Fix login redirect (Todo, work)`. `brain-swap templates` lists the templates.

Park a note. It is read from standard input, one line per part:

```sh
brain-swap park --card W-1 <<'EOF'
Doing: tracing the redirect
Next: add a test for the callback
Watch out: staging uses a different host
EOF
```

Read it back, list cards, move a card:

```sh
brain-swap show W-1
brain-swap show W-1 --all
brain-swap ls
brain-swap ls --open
brain-swap move W-1 Doing
```

`show` prints the latest note, `--all` adds the older ones. The default columns are Todo, Doing and Done; `c` on the board changes them (see [Columns](#columns)).

Link a session to a card, then see what a session is linked to:

```sh
brain-swap link W-1 --session <session-id>
brain-swap context --session <session-id>
```

`brain-swap jump W-1` focuses the pane that runs the card's session: the recorded pane, or the pane the session moved to; outside herdr it prints `not in herdr` and the folder where the card was parked.

Bring a deleted card back from the trash into a column:

```sh
brain-swap restore W-1 Doing
```

The column is matched as for `move`, ignoring case. Only `restore` finds a card in the trash; `show`, `move` and the other commands print `W-1 not found` for it.

`brain-swap --version` (or `-V`) prints the version you run; `?` in the TUI shows it too.

## The board

Run `brain-swap` with no arguments. The top row names the board, its folder and how many cards it holds. Each column is a box titled with its name and card count; the focused one is bright. A card shows its ID and title, the title wrapped under itself to at most three rows and cut with `…` past that, then a row with the age of its latest note and its Next line (or `no note`). A column shows whole cards only. On a screen of 30 rows or more a blank row follows each card. Below the columns, a cyan box shows the selected card's latest note with its folder and pane; it is hidden under 20 rows.

`v` shows the preview pane on the right instead: the selected card's title, ID, column and template, its latest note, its todo items and its sessions, as card detail's Sessions box lists them. It follows the selection. While it shows, the bottom note box is gone. Under 100 columns the pane does not fit and the board keeps the bottom note box. brain-swap remembers whether the preview was on and starts that way next time. Inside herdr it asks once, when the pane appears, which sessions are live.

`z` folds the focused column into a bar three columns wide with its name written top to bottom and its card count, so a long column such as Done stays out of the way; the other columns share the width. `z` on a folded column unfolds it and selects its first card. `h` `l` still stop on a folded column, with no card selected, so card keys do nothing there; a card moved into it with `H` `L` disappears into the bar. brain-swap remembers each board's folded columns and starts with them folded, on the newest card of an unfolded column.

Default keys:

| Key | Board | Card detail |
|-----|-------|-------------|
| `h` `j` `k` `l` or arrows | move the selection | `j` `k` move within the selected section |
| `H` `L` | move the card one column left or right | |
| `o` `enter` | open the card | go to the selected session |
| `r` | jump to the card's session, or resume it | the same, or for the selected session or older note |
| `n` | new card (pick a template, type a title) | |
| `e` | edit the card in your editor | edit the card |
| `d` | delete the card (asks first) | delete the card (asks first) |
| `t` | open the trash | |
| `c` | edit the board's columns | |
| `b` | switch board | |
| `v` | show or hide the preview pane | |
| `z` | fold or unfold the focused column | |
| `tab` `shift+tab` | | select the next or previous section |
| `m` | | move the card to a column |
| `space` | | tick or untick the selected todo item |
| `a` | | add a todo item |
| `p` | | park a note |
| `P` | | promote the note shown to the latest note |
| `u` | | open a URL of the card |
| `y` `Y` | | copy the note shown, copy the card ID |
| `ctrl+d` `ctrl+u` | | page through the selected section |
| `?` | the keys of the board | the keys of card detail |
| `q` `esc` | quit | back to the board |

`?` works in the board, card detail, the trash and the column editor. Its first row names the brain-swap version you run. Below it lists the keys of the view you are in: each key, what it does and its config name for rebinding, then any warnings. A row at the bottom of each view shows its keys with a word each, the most used first and as many as fit the width, and `? help` at the right; `hint_line = false` hides it (see [Configuration](#configuration)).

Menus, prompts, messages and help open in a box in the middle of the screen, over the view you opened them from, which stays in sight, dimmed. In a list menu (switch board, the column menus, the session menu, the resume menu and the URL list) rows 1 to 9 show their number: pressing it picks that row at once, as moving there and pressing `enter` does. The template menu has no numbers; it uses each template's letter.

### Card detail

`o` or `enter` on the board opens the card. The top row shows the card's ID, title, column and the age of its latest note. Below it, on the left, a sidebar lists the card's sections; on the right, the latest note sits in a cyan box that never scrolls away, with its folder, pane and session on its bottom border, and under it a box shows the section selected in the sidebar. Nothing is edited in place: `e` opens the card file in your editor, as on the board.

The sidebar lists `Todo` with its done and total items, `Sessions` with their count, `Timeline` with the number of older notes, then the card's own text: `Body` for any text above its first `##` heading, then each `##` section that has text, in file order, and the card's history. An empty heading and a `## Todo` heading (its items are in `Todo`) have no row. `Context` and `History` are dim. Card detail always opens on `Todo`.

`tab` selects the next row and `shift+tab` the previous one, both wrapping around. `j` `k` move inside the selected section's box: the todo list and the session list move their selection, the timeline selects an older or a newer note, and a text section scrolls a line. `ctrl+d` `ctrl+u` do the same ten rows at a time. The `Sessions` box lists the card's sessions as the `r` menu does (see [Resuming a session](#resuming-a-session)); `enter` or `r` on one goes to it.

Inside herdr, a note with a session is marked `live` when a herdr pane runs that session, and `dead` when none does. herdr is asked once, when card detail opens. Outside herdr, or when herdr does not answer, there is no mark.

The note shown is the selected note of the timeline while `Timeline` is selected, and the latest note otherwise. `r` acts on it (see [Resuming a session](#resuming-a-session)), `y` copies it, and `P` (promote) appends a copy of it, with its place and its `auto` mark, as the new latest note, so that `/bs-back` and `r` use it.

- `m` opens a menu of the board's columns, starting on the card's own, marked `(current)`. Pick a column with `j` `k` and `enter` to move the card there; card detail stays open. `esc`, or picking the current column, changes nothing. `H` `L` do not move the card in card detail.
- The todo list holds every `- [ ]` and `- [x]` line of the body, indented or not, outside code blocks. With `Todo` selected, `space` ticks or unticks the selected item and saves the card. `a` asks for a new item from any section: type it and press `enter`, or `esc` to cancel. The item goes on the line after the last todo item; with none, under a new `## Todo` heading at the end of the body. Both record `edited` in the card's history.
- `p` opens the park form: Doing, Next and Watch out, filled in from the latest note. `tab` moves between the parts, typing adds at the end of the focused part and `backspace` removes its last character. A paste goes in as one line, here and in every other prompt. `enter` appends the note, as `/bs-park` does, with the place of the latest note (its folder, pane and session), not the place of the board; `esc` cancels. The note stays `auto` when the latest note was `auto` and you kept one of its parts unchanged.
- `u` opens the card's URL, any `http://` or `https://` address in its title, body or notes, with `xdg-open` (`open` on macOS). With several URLs it shows a list to pick from; with none it says `no URL in this card`.
- `y` copies the note shown as `Doing:`, `Next:` and `Watch out:` lines, `Y` copies the card ID. The clipboard is reached through `wl-copy`, `xclip` or `pbcopy`, the first one found; with none it says that no clipboard tool was found.
- `d` deletes the card after asking, as on the board.

### Resuming a session

A card's sessions are every Claude Code session that parked a note on it, and every session whose last `/bs-card`, `/bs-link` or `/bs-park` named it. So `r` reaches a session right after `/bs-card` or `/bs-link`, before any park. A session that only linked the card drops off once it links or parks another card.

With one session, `r` acts on it at once. With two or more, `r` opens a menu of them, the most recently active first and selected, and numbered: press a number, or pick a row with `j` `k` and `enter`; `esc` closes it. Each row shows the session's name, `live` or `dead`, its pane, `parked` or `linked` with the age, the folder, and below it the `Next:` of that session's latest note on the card. The name is the herdr pane's title: Claude Code sets it to the `/rename` name, or else to its own title for the conversation. A live session shows its pane's current title; a dead one shows the title saved at its last `/bs-card`, `/bs-link` or `/bs-park` inside herdr; with neither, the first 8 characters of the session ID.

In card detail `r` acts the same, on the selected session while `Sessions` is selected, and on the selected note while `Timeline` is selected. The note or link must come from a Claude Code session inside herdr, which records the session and its pane; otherwise `r` says `no session to resume`, and with neither a note nor a link, `no note yet`. Outside herdr it prints `not in herdr` and the folder.

When a herdr pane runs the session, `r` focuses that pane and the board closes. herdr sees the session through its Claude integration (`herdr integration install claude`).

When no pane runs the session and resume is off (the default), `r` says how to turn it on. With `claude_resume = true` (see [Configuration](#configuration)), `r` shows a menu with nothing selected:

- `new pane` splits the focused pane of the focused herdr workspace, the one the board was opened over, to the right.
- `new tab` opens a tab in that workspace.
- `new workspace` opens a herdr workspace labelled with the card ID.

Pick a row with `j` `k` and press `enter`, or press `esc` to create nothing. The new pane starts in the folder of the note or link and runs `claude --resume <session>`, the board closes and the new pane has focus. The next `r` on the card jumps to it. If that folder no longer exists, `r` says `folder <path> is gone` and shows no menu.

### The trash

`d` asks `Delete W-1 <title>?`: `enter` deletes, `esc` keeps the card. A deleted card moves to the `trash/` folder inside the board folder. Nothing is removed from disk, and a new card never gets its number.

`t` opens the trash: the deleted cards, the most recently deleted first. `enter` on one opens a menu of the board's columns, starting on the card's own column, marked `(current)`. Pick a column with `j` `k` and press `enter` to restore the card there, or `esc` to go back. `q` or `esc` leaves the trash.

### Columns

`c` opens the column editor: the board's columns from first to last, each with its number of cards. Select a column with `j` `k`, then:

- `a` adds a column after it: type the name and press `enter` (`esc` cancels).
- `e` renames it the same way. Its cards stay in it: their `column:` line changes too.
- `K` `J` move it up or down.
- `d` removes it.
- `q` or `esc` goes back to the board.

Each change is written to the `columns:` line of `board.md` at once. The first and the last column stay in place: they can be renamed, but not moved or removed, and no column is added after the last. The columns between them can be added, renamed, moved and removed. A board keeps at least 3 columns, and a column that still has cards cannot be removed. A name cannot be empty or contain a comma, and no two columns share a name, ignoring case. When the editor refuses a change, the status line says why.

A card whose `column:` is not one of the board's columns, after a hand edit of the card or of `board.md`, is not on the board. When `brain-swap` opens a board with such a card, it first shows the card's ID, title and column with a menu of the board's columns: pick one with `j` `k` and `enter` to move the card there, or press `esc` to skip it. A skipped card stays off the board, and its menu comes back the next time `brain-swap` opens the board; switching boards with `b` shows no menu. Until then `ls` and the picker leave the card out, while `show`, `move` and the other commands that take its ID still find it.

### Card history

Each card file keeps a `## History` section just before `## Timeline`, one line per event, oldest first: `created in <column>`, `moved <from> -> <to>`, `edited`, `trashed` and `restored`. `edited` comes from a save through `e` and from a todo change in card detail. Parks are notes, not events, and a column rename or a hand edit of the file records nothing. The history ends at the next heading, so a section you add between `## History` and `## Timeline` is still part of the card's body. Card detail, `show`, `context` and `/bs-back` leave the history out; `e` shows it.

## Configuration

The config is `~/.config/brain-swap/config.toml` (or under `$XDG_CONFIG_HOME`). It is written with all defaults on first run. There you change the boards, the default board, the editor, session resume, the hint row and every key. Custom templates go in `~/.config/brain-swap/templates/`. Boards are plain markdown folders, by default `~/.local/share/brain-swap/<board>`.

`claude_resume = true` lets `r` resume an ended session (see [Resuming a session](#resuming-a-session)). `hint_line = false` hides the key hint row at the bottom of each view. Set both at the top of the file, before `[boards]`: under the `[boards]` or `[keys]` header they are read as a board or a key, and the config does not load.

Under `[keys]`, each action takes a key or a list of keys by its config name, which `?` shows next to the key, for example `move_left = "ctrl+h"`. `new = []` leaves an action without a key; `?` shows it as `unbound`.

If brain-swap warns `key config: jump: unknown action`, replace `jump = "enter"` with `resume = "r"` under `[keys]`, and change `open = "o"` to `open = ["o", "enter"]` so that `enter` opens the card.
