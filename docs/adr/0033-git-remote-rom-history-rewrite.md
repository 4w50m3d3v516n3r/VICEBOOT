# ADR 0033: Private GitHub remote; ROMs removed from the history before the first push

Status: accepted, 2026-12-07 (owner: private repo `github.com/4w50m3d3v516n3r/VICEBOOT`, one
branch `main`; rewrite approved, history put on top of the remote's first commit).

## Context

Before the first push the history was checked for ROMs (CLAUDE.md rule 4). The VICE 3.10 vendor
commit had six ROM images without a `.bin` extension, so `/vice/data/**/*.bin` in `.gitignore` did
not catch them: `vice/data/C128/kernalfi`, `kernalfr`, `kernalit`, `kernalno` (C128 KERNALs,
16 KiB each), `vice/data/PET/chargen.de` (2 KiB), `vice/data/SCPU64/scpu64` (64 KiB). They were in
every commit from the vendor commit on. No other binary outside `vice/` was ever committed; the
binaries in `vice/` are VICE's own fonts, icons and reSID wave tables. The remote already had one
commit (`d78aaa5`, an MIT `LICENSE`).

## Decision

- `git filter-branch` over all 119 local commits: the six files removed from every commit, the
  remote's `LICENSE` added to every commit, the first local commit's parent set to `d78aaa5`. Every
  commit was compared with its original afterwards: messages and dates the same, trees differ only
  in those seven paths.
- The six files stay on the local disk (VICE's tree is complete; the build only reads
  `vice/data/C64`) and are listed in `.gitignore` by name.
- Commit hashes quoted in the docs were replaced with the new ones (map kept with the backup).
- Backup of the history before the rewrite: `F:\src\viceboot-before-rom-rewrite-2026-12-07.bundle`
  (outside the repo; contains the ROMs: never upload it).

## Alternatives

- **`git rm` in a new commit**: the ROMs would still be in the pushed history. Rejected.
- **Squash everything into one commit**: loses the history the ADRs and PROGRESS refer to.
- **Force-push over the remote's `LICENSE` commit**: the owner chose to keep it.
- **`git filter-repo`**: not installed; `filter-branch` is enough for a linear history of 119
  commits (75 s).

## Consequences

- Hashes from before 2026-12-07 in old notes, logs or messages no longer exist in the repo
  (they are in the backup bundle).
- The root `LICENSE` (MIT) conflicted with ADR 0004 (OS crates GPL-2.0-or-later) and with `vice/`
  (GPL-2.0); the owner chose GPL, the root `LICENSE` is the GPL v2 text since (ADR 0004
  addendum 1).

## Addendum 1 (2026-12-11): the owner's PC names removed from the history

The owner asked for fictitious names instead of the names of their PCs (`DESKTOP-ORION` and
`LAPTOP-VEGA` now; one of the old names was the desktop's Windows computer name, which
`tools/hwprobe.ps1` wrote into its reports; it no longer does). After the rename commit the owner
chose to rewrite the history as well (option 2 of two; the other was to move only the `v0.1.0`
tag) and force-push.

- `git filter-branch --index-filter` over all 132 commits and the `v0.1.0` tag: in every commit
  the files that contained a name got the new names (`sed`, byte-exact otherwise: CRLF and BOMs
  kept), the three files named after the PCs were renamed, and the commit messages got the new
  names. Checked afterwards: no blob, path, commit message or tag reachable from `main` or
  `v0.1.0` contains an old name; for each of the 132 commit pairs, author, committer, dates and
  message (apart from the names) are the same, and only files that contained a name differ; the
  newest tree is identical to the one before the rewrite.
- Every commit got a new hash, the remote's first commit too (`d78aaa5`, was `c602f59`:
  `filter-branch` writes each commit anew). Hashes quoted in the docs were replaced with the new
  ones; the old-to-new map is kept with the backup.
- Backup of the history before the rewrite: `E:\src\viceboot-before-name-rewrite-2026-12-11.bundle`
  (outside the repo; contains the old names: don't upload it).
- GitHub keeps commits that no ref points to for a while after a force-push; reachable by their
  old hashes until GitHub's garbage collection or a support request removes them.
