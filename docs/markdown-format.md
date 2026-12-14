# Mynota Markdown file format (version 2)

Reference for anything that reads or writes a meeting file: Mynota itself and the knowledge base (KB) that shares the export folder. Decision and reasons: [ADR 0025](adr/0025-markdown-file-as-source-of-truth.md). Reader and writer: `app/src-tauri/src/md_parse.rs` and `md_format.rs`.

## Principles

- **The `.md` file is the data.** Mynota reads back everything the KB writes in it. `meeting.json` only keeps what a Markdown file cannot carry (audio, end of each segment, timed words, voice groups, verification flags, fingerprints): a cache attached to the file. When the two differ, the file wins and the cache of the changed lines is dropped.
- **The markers are the contract**: `<!-- mynota:begin <zone> -->` ... `<!-- mynota:end <zone> -->`, stable English identifiers. Never delete or rename a marker, nor `mynota_id`.
- **Nothing you write is overwritten.** Mynota writes a zone only for an action made in the app, after re-reading the file. A zone that changed in the file since Mynota last wrote it is left alone and shown as modified; an action that would replace it (regenerate, re-transcribe) asks first. Text outside the markers and front matter keys Mynota does not know are never touched, and an existing file is never rewritten as a whole.
- The KB may write anywhere: freely outside the markers, inside the blocks following the syntax below.
- UTF-8 (a BOM is tolerated), line endings kept, atomic writes (hidden temporary `.<name>.tmp`, then rename: a tool watching the folder should ignore these files).

## Front matter

```yaml
---
title: Weekly team meeting
date: 2026-12-11T14:00:00        # local time, no time zone
duration: 00:52:10               # computed by Mynota, absent without audio
category: Team                   # computed from the folder, absent at the root
tags:
  - team
  - client-x
language: fr                     # `auto` when no language was chosen
speakers:                        # computed from the transcript lines
  - Me
  - Alice Martin
sources:                         # computed: transcripts present
  - audio
status: summarized               # to-summarize | summarized | archived
mynota_id: 0b8f...               # never modify
mynota_format: 2                 # never modify
---
```

Lists use the block style (the one of Obsidian's Properties). A key can hold a scalar, a block list or an inline list `[a, b]` when read.

| Keys | Owner |
|---|---|
| `title`, `date`, `tags`, `language`, `status` | the KB may change them; Mynota reads them |
| `duration`, `speakers`, `sources`, `category` | computed by Mynota: a change is ignored and recomputed (`category` from the file's folder) |
| `mynota_id`, `mynota_format` | never modify |
| any other key | belongs to the KB, kept as is |

## Block syntax

A block starts with an English title `## <label>`, then its content. French labels exist only in the app. An empty block keeps its markers and has no title; a block the KB fills may add the title or not.

| Block id | Title | Content |
|---|---|---|
| `summary:<model>` | `Summary` (`meeting-notes`), `Action items`, `Decisions`, `Key points`, `Divergences`; another model: its id, capitalized | free Markdown following the model (`templates/<model>.json`) |
| `notes` | `Notes` | free Markdown; a line `[hh:mm:ss] text` is a timed note |
| `pasted:<n>` | the label of the pasted summary | free Markdown (`<n>` is the stable id of the pasted summary) |
| `transcript:<source>` | `Transcript (audio)`, `Transcript (<import>)` | one line per segment (below) |

### Transcript lines

```
[hh:mm:ss] Name: text
```

- correct the text or the name: allowed, read back (the original text is kept in the app);
- delete a line: deletes the segment;
- a line without a timestamp continues the previous segment;
- a line added with a timestamp creates a segment;
- do not change the timestamps: they tie the line to the audio;
- no known speaker: `[hh:mm:ss] text`, or `[hh:mm:ss] ?: text` when the text itself starts like `Name: `.

## Order (new file)

1. front matter
2. `summary:meeting-notes` ("Summary" in the app)
3. `summary:action-items`
4. `summary:decisions`
5. `summary:key-points`
6. `summary:divergences` (several sources only; not written yet)
7. other summary models
8. `notes`
9. `pasted:<n>`, one block per pasted summary
10. `transcript:audio`, then `transcript:<import>` last

The first four summary blocks and `notes` are always written, empty when there is nothing yet. `transcript:audio` exists once the meeting has a transcript. A block added later is inserted at its rank when a neighbouring block is in the file, at the end otherwise.

## File name and place

- classified meeting: `<root>/<category>/YYYY-MM-DD_hh-mm_<title>.md`
- unclassified meeting: `<root>/YYYY-MM-DD_hh-mm_<title>.md` (no `category` key)
- unclassified: `<root>/YYYY-MM-DD_hh-mm_<title>.md`

`<root>` is the export folder. The name never changes after creation. To reclassify, move the file: Mynota follows it by `mynota_id` and recomputes `category`.

Folders: one level of classification. The first folder under `<root>` is the `category`; nothing deeper counts (a file in `<root>/Team/Weekly/` has `category: Team`). There is no second key and no sub-folder in Mynota: a sub-folder created by the KB stays on the disk and is not shown as a folder. Creating, renaming or deleting (when empty) a folder in Mynota does it on the disk; a folder created by the KB appears in Mynota at its next listing (start, return of focus). Moving a meeting in Mynota moves its file (a name already taken gets `-2`, `-3`...) and rewrites `category`. Editing `category` alone in the front matter moves nothing: it is recomputed from the folder. A `series` key written by an older version is no longer known to Mynota: it is left as it is, like any key of yours. A folder name loses the characters Windows forbids (`< > : " / \ | ? *`), is cut at 60 characters, and a path over 240 characters is refused.

Tags: free, written the way Obsidian does (lowercase, dashes for spaces, no `#`, letters/digits/`_`/`-`/`/`, at least one letter). Edit them in Mynota (chips, with the tags already in use proposed) or in the file (`tags:` as a block list or `[a, b]`): both are read, the file's notation is kept when the tags are the same, and a change in the file is never overwritten.

## Files written by earlier versions (format 1)

A file without `mynota_format` has the blocks `transcript`, `summary` and `notes`. When Mynota rewrites it, it moves it to format 2 only if nothing is lost: no text outside the markers, and each block still as Mynota wrote it. Front matter keys of the KB are kept. Otherwise the file is left exactly as it is, and the meeting shows that its file is in the old format.

## How Mynota reads the file back

The app displays a meeting from its file. It reads the file when the meeting is opened, when the window gets the focus and before each write (`md_sync.rs`, `md_import.rs`). It does not watch the folder. For each zone that changed since Mynota last wrote it:

- `title`, `date`, `language`: taken as written. `status`: `archived` archives the meeting, `to-summarize` or `summarized` unarchives it, any other value is yours and stays. `tags`: read on every pass.
- `duration`, `speakers`, `sources`: computed by Mynota. An edit is ignored and the computed value written back.
- `summary:<model>`, `pasted:<n>`, `notes`: the block content replaces the stored one. A block emptied removes the summary or pasted summary. A first line `## ...` that is not the expected English title is kept as content.
- `transcript:audio`: each line is matched to a stored segment by its timestamp (to the second), then by order among segments sharing it. A changed text updates the segment (the text the model produced stays in the app); a changed name moves the line to the speaker shown under that name, or creates one; a deleted line removes the segment; a new timestamped line creates one. The audio hints of changed lines are dropped.
- While a recording is running, only `notes` is read.
- Notes typed in the app and not written yet win over the file's notes: the zone is shown as modified and left alone.
- A format 1 file is not read.

Re-transcribing, detecting speakers or regenerating a summary replaces what you wrote in the file: the app asks first.

The export folder is required. The first time one is chosen, every existing meeting is exported once (progress shown).

## Imported transcripts (P7)

A transcript made by another tool (Teams: `.vtt`, or text copied from its Transcript pane, or `[hh:mm:ss] Name: text` lines) becomes a `transcript:<source>` block (`## Transcript (<source>)`), after the audio one, and its source is listed in `sources`. Timestamps are those of the source, not of a mynota recording. The lines are cached in `imported-transcripts.json` next to `meeting.json` (never in the meeting DTO). A correction made in the file is read back like the audio transcript's; importing the same source again replaces it. The app shows imported transcripts read-only: the file is where they are corrected. Names of the source are display names; matching them to mynota's speakers is a later phase.

## Opening a note (P9)

"Open a note…" (home screen) takes a `.md` file of the export folder that has no `mynota_id` and makes it a meeting without audio. Nothing is moved or rewritten: the front matter keeps its keys, the body stays where it is, outside the blocks (like any text of yours). The file only gains `mynota_id`, `mynota_format: 2` and the blocks it lacks, appended after the body (at their rank when some blocks already exist). The title is the front matter `title`, else the first `# ` heading, else the file name. `category` comes from where the file sits (first folder). A file that already has a `mynota_id` of a known meeting just opens that meeting. There is no automatic detection of notes: the action is explicit. The file is written only if it did not change since it was read.
