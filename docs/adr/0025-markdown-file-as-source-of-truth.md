# ADR 0025: The Markdown File Is the Data (Format 2)

**Status**: Accepted, writer and reader implemented on `harness/p2-format-v2`; display from the file, classification and the other phases follow
**Date**: 2026-12-11
**Builds on**: [ADR 0019](0019-markdown-export-contract-and-export-folder.md), [ADR 0022](0022-meeting-hub-notes-and-linked-export.md)
**Supersedes in part**: the export layout of ADR 0019 and the "Export layout and what the app may overwrite" section of ADR 0022 (both now say so)
**Context**: Until now Mynota displayed `meeting.json` and wrote a Markdown file as an output. A knowledge base (KB) now works on the same files: it fills summaries, corrects transcripts (they often contain errors), changes `status`, adds `tags`. Two audits showed the export overwrote such edits (empty blocks refilled, keys rewritten, lists corrupted). The user decided that the file is the data and that corrections made in it are always kept.

## Decision

### 1. The `.md` file is the source of truth

Mynota displays the meeting from its file and reads it again on opening, when the window regains focus and before each write. `meeting.json` becomes a cache of what Markdown cannot carry: audio, end of each segment, timed words, voice groups, verification flags and the fingerprints of what Mynota last wrote. When they differ, the file wins and the cache of the changed lines is dropped. (Reading for display is a later phase; this ADR fixes the format and the rules.)

### 2. Format 2

Front matter (block-style lists, `sources`, `mynota_format: 2`, later `category`) then one marked block per section with a stable identifier: `summary:<model>`, `notes`, `pasted:<n>`, `transcript:<source>`. English titles. Order: summaries, notes, pasted summaries, transcripts. The full syntax is in [`docs/markdown-format.md`](../markdown-format.md), which is the reference given to the KB. The transcript line syntax is strict and read back: `[hh:mm:ss] Name: text`, a line without a timestamp continues the previous one.

### 3. Who owns what

Each zone (a block, a front matter key group) has an owner. The KB may change `title`, `date`, `tags`, `language`, `status` and write in blocks; Mynota computes `duration`, `speakers`, `sources` (and `category` from the folder); `mynota_id` and `mynota_format` are never modified. Any other key belongs to the KB.

### 4. Never overwrite

Mynota writes a zone only for an action made in the app, after re-reading the file. Per zone it remembers the fingerprint of what it wrote; a zone that no longer matches was edited elsewhere and is left alone (shown as modified). An action that would replace it (regenerate, re-transcribe) asks for confirmation. Text outside the markers and unknown keys are never touched; an existing file is never rewritten as a whole.

### 5. Files of format 1

A file without `mynota_format` is moved to format 2 when Mynota rewrites it, only if nothing is lost: no text outside the markers and every block matches its fingerprint. Otherwise it is left as it is and the meeting says so. Files with no fingerprint (exported before the fingerprints existed) cannot be proven unmodified and also stay as they are. They were experiments; this is accepted.

### 6. Physical classification (implemented later)

The export folder tree is the classification: `<root>/<category>/<file>.md`, one level (decision 2026-12-14, it was two: category and series), unclassified meetings at the root. `category` is computed from the location; reclassifying is moving the file, and Mynota follows it by `mynota_id`. The sidebar mirrors the tree.

## Consequences

- The KB gets a stable, documented contract; a corrected transcript can be read back without losing the original text.
- More blocks than before: a first export has several empty blocks (their markers are the contract).
- A format 1 file with personal text outside the markers stops following the meeting until the user relinks or recreates the export.
- Numbering of pasted summaries relies on their stable id, never reused.

## Open Risks

- Two languages for the same summary model share the block `summary:<model>`: the most recent one is written.
- A name containing `: ` in a transcript line is split at its first `: `; a speaker name with a colon is not representable.
- The reader is not wired to the display yet: until then the file is read only to decide what may be written.

## Addendum (P4): classification by the folder tree

The first level of the export folder is the category (`docs/markdown-format.md`). The sidebar folders are those directories: `tree_sync.rs` creates, renames, deletes (when empty) and files on the disk, and a listing brings the folders and each meeting's folder in step with the tree (a file the KB moved is found by `mynota_id`). `category` and `tags` are front matter keys written by Mynota (the first calculated from the location, the second free and read back). Folders of the old two-level layout are folded into their category at the next listing (files untouched). The old flat folders become categories at the first listing. Path rules (forbidden characters, 60 characters per folder, 240 for a whole path) are in `classement.rs`.
