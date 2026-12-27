# Design notes

## The question this answers

Claude Code hands a statusline a JSON payload describing the *session*: model,
context window, rate limits, cwd, transcript path. Practically every statusline
in the ecosystem renders that payload prettily and stops there.

`telltales` treats the payload as a starting point rather than the subject. The
interesting question, once you run more than one agent-adjacent tool in a repo,
is not "how many tokens have I used" — the answer is on screen already — but
**"is the apparatus around this session actually wired up?"**

Three failures motivated it, all silent:

1. A delegation plugin was enabled globally but off in the repo I was in, so
   `/codex` did nothing and I did not find out for twenty minutes.
2. A `HANDOFF.md` was two days old. The `SessionStart` hook dutifully reinjected
   it, and I spent a while acting on stale context.
3. A skill I was sure was loaded was actually an old version sitting in
   `~/.claude/plugins/cache/`, from a plugin I had since disabled.

None of those are session state. All three are one filesystem read away, and all
three are exactly the kind of thing a dashboard warning light is for.

## Why the sections show only a name

The obvious design is `codex:completed` or `⚡ codex (review, 2m)`. Both were
tried and both are wrong for the same reason: **the line has a width budget and
this information has a very low duty cycle.** Ninety-five percent of the time the
right answer is "fine, carry on", which deserves zero characters of explanation.
The remaining five percent needs to be impossible to miss.

That is precisely what an automotive tell-tale is optimised for, and the
regulatory definition (FMVSS 101, ECE) says so outright: *a binary indicator of
malfunction or operation.* The oil light does not print a pressure reading. It is
dark, or it is red.

So each rig section costs a fixed six-or-seven characters and carries its whole
state in the colour. `codex` in grey is a different sentence from `codex` in bold
red, and neither one costs more than the other.

The corollary is that **the colour vocabulary is the API**, which is why
[colors.md](colors.md) is normative and the tests assert against it.

## Why the line breaks between blocks and never inside one

A terminal too narrow for one row gets several, and the break lands only
between identity, session and rig. The alternative — filling each row to the
column and letting the break fall wherever it lands — reads as wrapped text,
not as a dashboard: `codex` and `kimi` and `handoff` mean what they mean
against each other, and a row boundary through the middle of them costs more
than the row it saves.

So a block is the atom. Packing is greedy, which keeps the layout monotonic in
the width: widen the terminal and rows merge, narrow it and they split, with no
threshold where the whole line rearranges itself. A block wider than the
terminal keeps its row and wraps — the honest failure, and the one the
truncation question above is still open on.

The width itself cannot be measured from inside the script: Claude Code
captures stdout into a pipe, so `tput cols` and every language-level equivalent
see nothing. It exports `$COLUMNS` and `$LINES` from its own terminal before
running the command, and that is the only handle there is. When it is absent
the line falls back to a single row, because a wrong guess about the terminal
is worse than the long line every earlier version printed.

## Why `project_dir` and not the cwd

`workspace.project_dir` is the session root. It does not move when you `cd` into
a subdirectory; `cwd` does.

Every section that answers "what is true of this *project*" — plugin enablement,
job state, handoff, local skills — must key off `project_dir`. Keying off the cwd
produces a specific and confusing bug: descend two directories and your skills
drop to zero, your handoff disappears, and the tool appears to have forgotten
about a rig that is still perfectly in place.

The prompt is the one section that could legitimately follow the cwd, since it
is showing you where you are — and for two versions it did. It now pins to
`project_dir` by default, because in practice the cwd moves for reasons that
have nothing to do with where you are working: a command run against another
tree, a tool that leaves you somewhere else. Each move rewrites the widest
block on the line, which after the reflow landed also re-splits the rows and
resizes the bars. A line that rearranges itself because of a `cd` is reporting
on the shell, not on the project.

`path: cwd` restores the old behaviour for anyone who wants the line to track
the working directory. With the default, every section on the line now answers
for the same place.

## Why declared beats inferred

Handoff age could come from the state file's mtime. It does not, for two reasons.

The first is correctness: any tool that rewrites the file — a formatter, a
`touch`, a git checkout — resets the mtime without the content having been
refreshed, and a stale handoff starts reading as fresh. The failure is silent and
in the dangerous direction.

The second is that the kit itself reads the mark declared in the body. Two
components disagreeing about what "stale" means is worse than either definition
being slightly wrong, so `telltales` mirrors the kit rather than inventing its
own measure. The mirrored constants are called out in the source with a note to
keep them in sync.

The same reasoning makes a *future* mark unreadable rather than fresh. A stamp
an hour ahead does not describe an age; it describes a skewed clock or a hand
edit. Treating it as "very recently written" would be inferring the most
optimistic thing from evidence that something is wrong.

## Why unknown gets its own colour

Job statuses are a contract between two repositories that version independently.
If the plugin adds `timed_out` and this file has never heard of it, the old
behaviour — falling through to the idle style — makes the divergence invisible,
and worse, makes a timed-out job look like a quiet workspace.

Giving unknown states a loud colour of their own turns a silent drift into a
visible one. The cost of a false alarm here is a moment of confusion; the cost of
the silence is trusting a wrong reading.

## Why the bar uses two glyphs

The original used `━` for both filled and empty, distinguished only by the `dim`
attribute. That is invisible under `NO_COLOR`, invisible in high-contrast
terminal themes that flatten `dim`, and invisible the moment anyone copies the
line into an issue — in every one of those cases a 1% bar reads as 100% full.

Two glyphs cost nothing and make the fill level survive the loss of colour. The
colour then carries severity, which is a separate axis and degrades gracefully.

It also survives compression. The bars are the only part of the line whose
width is negotiable — every other character is a value or a label — so a
terminal that cannot fit the session block takes it out of them rather than
truncating the row. `BAR_WIDTH` is a maximum, not a size, and the floor is four
cells: 25% per cell still separates "just started" from "half" from "nearly
full", and below that the bar has stopped carrying the reading. All bars narrow
by the same amount, because they are read against each other and two scales on
one line would be a lie.

## Why it never tracebacks

A statusline runs on every render. If it throws, the user sees a stack trace
where their prompt should be, on every keystroke, and their only recourse is to
go edit `settings.json`. The blast radius of a bug is therefore much larger than
the bug.

So: bad stdin returns an empty line, a section that raises is dropped and the
rest of the line still renders, and every filesystem read is guarded. A missing
section is a small, self-explanatory degradation. A traceback is not.

## Open questions

- **Rich costs about 56 ms of the ~89 ms render.** It is used only to
  concatenate styled text into one line. All of it is confined to the render
  primitives block so it can be swapped for hand-rolled ANSI without touching a
  single section. Whether to do that is a question of whether ~60 ms per render
  is felt in practice.
- **No truncation of text.** The line reflows between blocks when `$COLUMNS`
  says it must, and the bars compress, but no *text* is abbreviated: a long cwd
  still pushes the identity block past the width and leaves the wrap to Claude
  Code — that block has no bars to give. Abbreviating intermediate path components (`~/w/d/status`) past a
  threshold is the likely answer. Width is no longer the obstacle it was — the
  payload still does not carry it, but Claude Code exports `$COLUMNS` before
  running the command.
- **The tmpdir fallback.** See
  [integrations/delegation-plugins.md](integrations/delegation-plugins.md).
