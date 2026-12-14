# Plyńuvio upstream backlog

Kept by the daily Plyńuvio upstream scout (report only). Stephen decides in his Plyńuvio chat; the scout never builds, merges or cherry-picks anything.

## How to read it

- **#**: U01, U02, ... shared with `backlog-archive.md`, never reused.
- **Priority**: 1 = take soon, 2 = take with the next upstream merge, 3 = maybe, 4 = no.
- **Verdict**: Bring in now (worth a cherry-pick before the next merge), Next upstream merge (arrives when Stephen next merges Nuvio Native), Heads-up (changes something Plyńuvio also changed; watch it at merge time), Not for us.
- **Risk**: Low (small; merges or cherry-picks cleanly), Medium (touches Plyńuvio's changes or shared code; needs a TV test), High (conflicts with Plyńuvio's changes or would undo one of its features).
- **Upstream**: Nuvio (Rofocale11/nuvio-native) or Płyń (plyn-tv/plyn).

## Guiding principles

Stephen's, in this order; adapted from Lume's on 2026-12-13. If Stephen edits them here, this version wins.

1. Stability is critical: nothing may introduce stability issues. Security, crash, hang and playback fixes rank highest.
2. Performance: no noticeable slowdowns; items that improve performance are strongly considered.
3. Simplicity: avoid adding too many complex features.
4. Never lose what works today: Plyńuvio's own changes (listed in README.md) must survive any merge.
5. Keep the fork cheap: take Nuvio Native as whole merges, ideally at its release points; cherry-pick only urgent fixes.
6. Easy to back out: every change can be undone by a release rollback.
7. Nothing new to keep secret, and nothing that writes to a real Plex account by default.

## Merge outlook

The scout rewrites this section every run.

- Baseline 2026-12-13: Plyńuvio 1.1.0 is built on Nuvio Native at 9fd0a3b (12 Dec, includes Nuvio v0.1.4) and Płyń at 1fb66a9 (7 Dec).

## New from the scout

New finds waiting for Stephen. The scout adds rows here (about 8 at most).

| # | Priority | Verdict | Risk | Upstream | Name | Description | Link | Added | Status |
|---|---|---|---|---|---|---|---|---|---|

## Decided

Stephen's list. The scout never adds rows here.

| # | Priority | Verdict | Risk | Upstream | Name | Description | Link | Added | Status |
|---|---|---|---|---|---|---|---|---|---|
