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

- Nuvio Native: 30 commits waiting since Plyńuvio's base (9fd0a3b); latest release still [v0.1.5](https://github.com/Rofocale11/nuvio-native/releases/tag/v0.1.5), 11 commits since (seedpipe engine U20, trailers U21, PostersPlus U22).
- Trial merge today: conflicts in 8 files: ipkroot/ctl/control, pkg/appinfo.json, rust-modules/Cargo.toml, rust-modules/Cargo.lock (identity/version, expected), app/bridge.rs (U05), app/nuvio.rs (U20/U21), nuvio-locales/brand.json and screens/src/legal.rs (U22).
- Plyńuvio moved to d30f338: U01-U03 cherry-picked (still 1.1.0 in appinfo).
- Płyń: latest release still v0.10.1; release lines unchanged.
- Nuvio Native is 39 Płyń commits behind (last took Płyń at 1fb66a9, 7 Dec).

## New from the scout

New finds waiting for Stephen. The scout adds rows here (about 8 at most).

| # | Priority | Verdict | Risk | Upstream | Name | Description | Link | Added | Status |
|---|---|---|---|---|---|---|---|---|---|
| U04 | 2 | Heads-up | High | Nuvio | Settings root drops Favorite libraries and Library order | Nuvio Native hides Favorite libraries and Library order (it only serves Movies and TV Shows), puts Account first and moves Home catalogues under Libraries. Plyńuvio lists real Plex libraries, so at merge time keep both rows for the Plex servers and check the Libraries menu still works. | [2cd34f24](https://github.com/Rofocale11/nuvio-native/commit/2cd34f2404c4430e976b41e956373c3e2ffe396c) | 2026-12-14 | New |
| U05 | 2 | Heads-up | Medium | Nuvio | Home focus warm removed | Deletes the 750 ms background detail prefetch that fired for every card the focus rested on; detail opens rely on caches instead. Fewer background requests, but it is the source of today's trial-merge conflict in app/bridge.rs: check that Plyńuvio's Home rows and detail opens from Plex and Discover cards stay quick after the merge. | [b143e97f](https://github.com/Rofocale11/nuvio-native/commit/b143e97fa8f116fa7e19c86de16a2ce0549c03d6) | 2026-12-14 | New |
| U06 | 2 | Next upstream merge | Medium | Nuvio | Trailers work on a fresh launch | Trailers refused with "no longer available" after a fresh launch until restart; the cold start gets a longer budget, failures are no longer cached as refusals, dead links re-mint, the first trailer starts faster with full-length tails, and fully age-gated titles fall back to a YouTube search. also: [92fb84d8](https://github.com/Rofocale11/nuvio-native/commit/92fb84d8a5a4381bd2b30e457076a841fb20f4c0), [1b00e806](https://github.com/Rofocale11/nuvio-native/commit/1b00e806a77d60ca13e2f87659e9a013f95ed1e5), [2adf4f6d](https://github.com/Rofocale11/nuvio-native/commit/2adf4f6d5ea3cdc9c2e7f9e1010898f53fc4c4dc), [1b05dc76](https://github.com/Rofocale11/nuvio-native/commit/1b05dc7666d29145008ecdb2fbb16c1640e87152) | [1b4dd9eb](https://github.com/Rofocale11/nuvio-native/commit/1b4dd9ebfcb2b2e9afefd9576e3f428762bb7e88) | 2026-12-14 | New |
| U07 | 2 | Next upstream merge | Medium | Nuvio | Related titles share one record | A title opened from Related, a collection or a cast page now shares the Home record: same poster, wordmark, cast and one Continue Watching card; Related shelves fill to ten, and vector wordmarks the app cannot decode are skipped. All in the in-process shim (shim_pms.rs), which Plyńuvio also changed for its source marks. also: [ac9ed25e](https://github.com/Rofocale11/nuvio-native/commit/ac9ed25effa633ccabd6e4565a49bfe2d2e616b7), [b5c90e72](https://github.com/Rofocale11/nuvio-native/commit/b5c90e72250fc468e0119d071ea00f2e3d0aea1d), [488e5543](https://github.com/Rofocale11/nuvio-native/commit/488e554349f9ba422c25eb7182ab19ce0737f27b), [24ef5e81](https://github.com/Rofocale11/nuvio-native/commit/24ef5e81f32ba1e053d851fbf25ebfb0011edf3e), [4ebc4b14](https://github.com/Rofocale11/nuvio-native/commit/4ebc4b14bb5e5d4afe6e92b9ca5c3d46a05bc3c3) | [2541b48f](https://github.com/Rofocale11/nuvio-native/commit/2541b48f6fd267d5b542ec5353e2f6d12efed4d2) | 2026-12-14 | New |
| U08 | 2 | Next upstream merge | Low | Nuvio | Torrent resume no longer sits on black | Resuming a restored torrent waited five to ten seconds on black for a prebuffer it never used; both waits are gone. | [6356f7eb](https://github.com/Rofocale11/nuvio-native/commit/6356f7eb5f88ee927d3b64fd98a4a761990b7110) | 2026-12-14 | New |
| U09 | 2 | Next upstream merge | Low | Płyń | Faster hot shaders on the Mali GPU | Leaner shaders for settled frosted menus, focused cards, pills and shadows, measured on the same TV family: about 3 to 8 percent less GPU time per frame on menus and library scrolling. | [e62d1bd2](https://github.com/plyn-tv/plyn/commit/e62d1bd229551a422ce3d8240ef954bd599352ca), [#1723](https://github.com/plyn-tv/plyn/pull/1723) | 2026-12-14 | New |
| U20 | 2 | Heads-up | High | Nuvio | Torrent engine swapped for in-process seedpipe | Nuvio Native drops the dlopened C++ libsbengine (libtorrent) for the vendored pure-Rust seedpipe engine linked into the app: 32 MiB RAM cache, a per-torrent prebuffer gate, torrent records kept in nuvio.redb across restarts, the old engine tree deleted. Very large (about 440 files, about 180 new crates, stripped binary budget raised to 36 MB) and it touches Makefile, Cargo files, boot.rs, run.rs, nuvio.rs and shim_pms.rs, which Plyńuvio also changed. At merge time resolve Cargo/Makefile carefully, then test torrent play and resume, and Plex playback, on the TV. also: [ca2ef29c](https://github.com/Rofocale11/nuvio-native/commit/ca2ef29c6847450f1ba35e7ea7b60b6c54d9d4ad), [95dcb447](https://github.com/Rofocale11/nuvio-native/commit/95dcb44799ce99b9f55a4ed79a7adf4c66a308a8), [344a970b](https://github.com/Rofocale11/nuvio-native/commit/344a970bd73b119305cad7b33fb5d0f3f0cb5349), [c68c8322](https://github.com/Rofocale11/nuvio-native/commit/c68c8322a1502be84256aa3849da872aa6e3367f), [9441648d](https://github.com/Rofocale11/nuvio-native/commit/9441648d33820de2d8d9e9a502bd1cd80ef090d7), [a33a0eec](https://github.com/Rofocale11/nuvio-native/commit/a33a0eecd48475295e5658885ba78ef834d1ca3d) | [c6a2f0b0](https://github.com/Rofocale11/nuvio-native/commit/c6a2f0b0dc8c12cb575a7a9171ba90f1711f6017) | 2026-12-15 | New |
| U21 | 2 | Next upstream merge | Medium | Nuvio | Trailers resolved in-process, no Node needed | Trailer lookup moves from a Node child process to Rust on the TV's own libcurl. The Node helper needed roughly Node 10+, so trailers did not work on webOS 4.x's old Node; now they can. Also stops five parallel probes from demoting healthy 4K trailers. Overlaps nuvio.rs, boot.rs, shim_pms.rs and Makefile (Plyńuvio changed them too). | [38cbc9b8](https://github.com/Rofocale11/nuvio-native/commit/38cbc9b8dfb6759a67bd9219260641cf91515a64) | 2026-12-15 | New |
| U22 | 2 | Heads-up | Medium | Nuvio | PostersPlus posters and landscape Continue Watching covers | Nuvio-side posters switch from BetterPosters to a public PostersPlus service with the Nuvio owner's chosen style (score line, tinted vignette), and Continue Watching cards get PostersPlus landscape covers. Touches poster.rs, shim_backend.rs, brand.json and legal.rs, the last two conflicting in today's trial merge. At merge time check that Plyńuvio's Plex/Nuvio source marks and its branding still draw right, and decide whether you want this look. | [ae2b1309](https://github.com/Rofocale11/nuvio-native/commit/ae2b1309c867ac8a5173419c1af92c5bbe18f394) | 2026-12-15 | New |

## Decided

Stephen's list. The scout never adds rows here.

| # | Priority | Verdict | Risk | Upstream | Name | Description | Link | Added | Status |
|---|---|---|---|---|---|---|---|---|---|
| U01 | 1 | Bring in now | Medium | Płyń | LG close-crash fix at exit | Stops the crash behind most fatal Płyń 0.10.1 crash reports: LG's SDL quits on its own timer when the TV closes an app, racing the app's own teardown. Touches the exit path Plyńuvio's Exit buttons use, so test Exit and Home-button close on the TV. | [e2528ac0](https://github.com/plyn-tv/plyn/commit/e2528ac01d824e2618b8851df03e0c913159624b), [#1731](https://github.com/plyn-tv/plyn/pull/1731) | 2026-12-14 | Taking: in the 1.1.1 test build (2026-12-14) |
| U02 | 1 | Bring in now | Medium | Płyń | Burn subtitle when a Plex remux dies | When the Plex server ends a remux while the app draws an embedded subtitle itself, playback died and a reopen could start a second encoder; now the server burns the subtitle in at the current position instead. Matters for Plyńuvio's Plex side. | [a06f6be1](https://github.com/plyn-tv/plyn/commit/a06f6be1e87a1140977d2f64cd6b71dc3bdf2613), [#1704](https://github.com/plyn-tv/plyn/pull/1704) | 2026-12-14 | Taking: in the 1.1.1 test build (2026-12-14) |
| U03 | 2 | Bring in now | Low | Płyń | Force Direct Play refusals fixed | With Force Direct Play on, the Plex server's decision step refused some files under the generic client profile, so they would not start. Small four-file player fix for Plex playback. | [e6cf984f](https://github.com/plyn-tv/plyn/commit/e6cf984f32d3ec098b2f661328b31eb91fa8e607), [#1719](https://github.com/plyn-tv/plyn/pull/1719) | 2026-12-14 | Taking: in the 1.1.1 test build (2026-12-14) |
| U23 | 2 | Bring in now | Medium | Płyń | No intro skip before the player reports a position | A resumed episode reports Playing before its first position; that gap read as position 0, so the intro skip was offered, and with automatic skip it could arm and jump back to the intro's end. Now nothing is offered or armed until a real position arrives. Small (7 files) Plex-player fix; not in Nuvio Native yet. | [2e30bc15](https://github.com/plyn-tv/plyn/commit/2e30bc15e2cd70d641e90a301406665e323e65c4), [#1744](https://github.com/plyn-tv/plyn/pull/1744) | 2026-12-15 | Taking: added to the 1.1.1 test build (2026-12-15) |
