# Plyńuvio upstream scout

This branch holds the notes of the daily Plyńuvio upstream scout, a scheduled task that reads the two projects Plyńuvio is built from and reports what is worth bringing in. It is report only: it commits to this branch and nowhere else, and never merges, cherry-picks, tags or releases anything. Stephen decides what to bring in, in his Plyńuvio chat.

## What it watches

- **Nuvio Native** ([Rofocale11/nuvio-native](https://github.com/Rofocale11/nuvio-native), branch `nuvio-native`): Plyńuvio's direct parent. Plyńuvio takes it as whole merges.
- **Płyń** ([plyn-tv/plyn](https://github.com/plyn-tv/plyn), branch `main`): Nuvio Native's parent, where most player, Plex and webOS fixes start. Nuvio Native merges it in batches; its `docs/nuvio/MERGE-AUDIT.md` and `docs/nuvio/UPSTREAM-COVERAGE.md` say which commits it took or skipped.

## Files

- `backlog.md`: the merge outlook, new finds, and Stephen's decided list.
- `backlog-archive.md`: finds filed as low priority or not for us.
- `seen.json`: what has been reviewed (upstream commits up to a sha, release tags, release lines, and the Plyńuvio commit they were compared with).
- `digests/YYYY-MM-DD.md`: one per day that had new finds.

## What Plyńuvio adds on top of Nuvio Native

These must survive any upstream merge (principle 4 in `backlog.md`). The authoritative list is `git log nuvio/nuvio-native..plynuvio` and `docs/release-notes/v1.*.md` on the `plynuvio` branch.

- The Plex servers on the owner's account beside Nuvio's catalogs, with Plex and Nuvio source marks on posters, and Plex Movies / Plex TV Shows naming.
- Its own app (`com.theshadillac.plynuvio`), name and logo, updated through Lume's App updates.
- Exit Plyńuvio in the profile menu and on Back at Home; Home rows headed by the catalog's own name.
- Skip back and Skip forward as two settings (10 seconds back by default).
- A Libraries menu control in place of the library pills, and a focus ring inside the focused card.
- The owner's Plex Discover rows leading Home (with same-host redirect following in `plx_net`).
- The Watchlist page showing the Plex Watchlist beside Nuvio's My List.
- Films not out for home viewing marked (clock mark, "In theaters" / "Coming ...") and explained in the stream picker.
