# Clipboard on jump fallback

## Problem

When `r` or `jump` cannot focus a pane (outside herdr, no session to resume, session not running with resume off, herdr not responding), it shows the working directory of the note. The user then has to select and copy that path by hand to open a session there.

## Proposal

In that fallback, `r` also copies the working directory to the clipboard, and the message says so.

## Open questions

- Is showing the working directory enough in practice, so this is not needed?
- Card detail's `y` and `Y` already reach the clipboard through `wl-copy`, `xclip` or `pbcopy`, the first one found; should the fallback reuse that, or use an OSC 52 escape sequence, which also works over SSH?
- Should `jump` on the CLI copy too, or only the TUI?
