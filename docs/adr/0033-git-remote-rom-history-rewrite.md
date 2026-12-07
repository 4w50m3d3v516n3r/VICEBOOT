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
commit (`c602f59`, an MIT `LICENSE`).

## Decision

- `git filter-branch` over all 119 local commits: the six files removed from every commit, the
  remote's `LICENSE` added to every commit, the first local commit's parent set to `c602f59`. Every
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
