//! **The Watchlist's I/O seam, answered by the shim's My List** (Fork Nuvio).
//!
//! Upstream's Watchlist page is built over the plex.tv Watchlist
//! (`discover.provider.plex.tv/library/sections/watchlist/all`). This fork has no plex.tv
//! credential: its list is the Nuvio account's saved library, fetched through `sync_pull_library`
//! and exposed by the in-process PMS shim. This module is the whole translation, in the shim's
//! terms:
//!
//! * **Identity.** A My List title's portable catalog id is the shim's numeric `ratingKey`,
//!   encoded as `NVIO` + the key in the same 12 bytes a discover id uses
//!   (`docs/nuvio/ID-MANAGEMENT.md`). Home, Detail and the Watchlist all derive the same value,
//!   so one membership answer serves all three.
//! * **Rows.** `page` reads the account's saved library through the shim and states each title as
//!   a `WatchItem`. The page's row state is "matched on the shim": `find` answers every title as
//!   held by it, so a tile is playable and opens the shim-backed Detail rather than a discover
//!   catalog page. `find` also lends each held copy its entry's UltraBlur corners (the derivation
//!   the shim stamps on the title's row), which key the page ground while its tile is focused.
//! * **Writes.** `write` maps the 12-byte id back to the key and calls the shim's own save/remove,
//!   the same path `/library/metadata/{rk}` takes.
//!
//! This adapts the old fork's `MyListIo` to this tree's Sans-IO job design: the store captures a
//! [`Snapshot`] of roster/reachability facts and hands it to the worker, and the profile identity
//! arrives as a `WatchlistInput` instead of being captured by the IO. A signed-out account has no
//! list, exactly as the page's "unavailable" read-out says.
//!
//! **Plyńuvio: the owner's Plex Watchlist beside My List.** With the owner's Plex token in the
//! shim's folder (`Account::plex_token`), the list is the Plex Watchlist's titles followed by My
//! List's, read from the real Discover provider (`account::owner_discover`: this fork's
//! `discover()` names the shim's stand-in). A Plex title is written to the Plex Watchlist and a Nuvio title to My
//! List, each by its own id. A Plex title opens the copy a Plex server holds; with none, it opens
//! as a Nuvio title (`Shim::title_key_for`, from the title's IMDb/TMDB ids) and plays from Nuvio.
use std::collections::HashMap;
use std::sync::Arc;

use plx_data::stores::watchlist_job::Snapshot;
use plx_data::watchlist::ledger::Intent;
use plx_data::watchlist::model::Reach;
use plx_data::watchlist::{WatchlistAuth, WatchlistIo};
use plx_plex::plex::account::AccountClient;
use plx_plex::plex::watchlist::{WatchItem, WatchKind, WatchPage, WatchRequest, WatchTransport, WatchlistError};
use plx_plex::plex::{GuidKind, GuidLookupError, GuidMatch, ServerId};

use super::nuvio;

/// The shim, when this boot has one. Host tests construct stores with no shim; they then behave as
/// a signed-out account (the read-out, not a panic).
fn shim() -> Option<Arc<plx_pmsshim::shim_pms::Shim>> {
    nuvio::handle().map(|h| h.shim.clone())
}

/// Canonical 12-byte catalog id for a Watchlist subject: a shim ratingKey that names
/// a title opened in both its catalog and synthetic forms maps to the one key the
/// Watchlist row and every Detail disc agree on. Discover ids and host tests with no
/// shim pass through unchanged.
pub(crate) fn canonical_hex(hex: [u8; 12]) -> [u8; 12] {
    let Some(key) = plx_plex::plex::rating_key_of_hex(&hex) else { return hex };
    let Some(shim) = shim() else { return hex };
    plx_plex::plex::hex_of_rating_key(shim.watchlist_rating_key(key))
}

fn shim_server() -> Option<ServerId> {
    plx_plex::plex::id_of_machine(plx_pmsshim::MACHINE_ID)
}

fn kind_of(entry: &plx_pmsshim::shim_pms::MyListEntry) -> WatchKind {
    if entry.type_ == "series" {
        WatchKind::Show
    } else {
        WatchKind::Movie
    }
}

fn guid_of(hex: &[u8; 12], kind: WatchKind) -> String {
    let tail = plx_data::watchlist::encode_hex(hex);
    match kind {
        WatchKind::Show => format!("plex://show/{tail}"),
        _ => format!("plex://movie/{tail}"),
    }
}

fn item_of(entry: &plx_pmsshim::shim_pms::MyListEntry) -> WatchItem {
    let hex = plx_plex::plex::hex_of_rating_key(entry.rating_key);
    let kind = kind_of(entry);
    WatchItem {
        hex: plx_data::watchlist::encode_hex(&hex),
        guid: guid_of(&hex, kind),
        kind: Some(kind),
        title: Some(entry.title.clone()),
        title_sort: Some(entry.title.clone()),
        year: entry.year,
        added_at: None,
        originally_available: entry.release.clone(),
        rating: entry.rating,
        summary: None,
        thumb: Some(entry.thumb.clone()),
    }
}

/// Each entry's UltraBlur corners, keyed by its ratingKey: the same derivation the shim
/// stamps on the title's row (`plx_pmsshim::shim_pms::blur_corners` over the entry's poster
/// proxy URL, which is the `poster_url` the row's own envelope seeds from). This is what the
/// Watchlist page's ground keys on while a tile is focused; without it every match answered
/// `blur: None` and the page stayed on the flat surface.
fn entry_blur(entries: &[plx_pmsshim::shim_pms::MyListEntry]) -> HashMap<i64, [[f32; 3]; 4]> {
    entries
        .iter()
        .map(|e| (e.rating_key, plx_pmsshim::shim_pms::blur_corners(&e.thumb)))
        .collect()
}

fn error_of(e: plx_stremio::model::Error) -> WatchlistError {
    match e {
        plx_stremio::model::Error::Status(401) => WatchlistError::Unauthorized,
        plx_stremio::model::Error::Status(404) => WatchlistError::NotFound,
        plx_stremio::model::Error::Status(code) => WatchlistError::Other(code),
        _ => WatchlistError::Transport,
    }
}

/// Plex Watchlist entries read per request (the provider refuses a page over 100).
const PLEX_PAGE: u32 = 100;
/// The most Plex Watchlist pages read for one list (a 1,000-title list).
const PLEX_PAGES: u32 = 10;

/// Plyńuvio: the owner's Plex account client, when the token is in the shim's folder.
fn plex_client(auth: &WatchlistAuth) -> Option<AccountClient> {
    let token = shim()?.account.plex_token()?;
    Some(AccountClient::new(&auth.client_id, Some(&token)))
}

/// Run `call` with `client`'s own transport aimed at the owner's provider: the request's base is
/// rewritten from this fork's `discover()` (the shim's stand-in) to `account::owner_discover()`. A
/// `devtriggers` build sends no write there unless the owner's live switch is on, as upstream's
/// own transport refuses one (`watchlist::live_writes_armed`).
fn plex_call<T>(client: &AccountClient, call: impl FnOnce(WatchTransport) -> Result<T, WatchlistError>)
    -> Result<T, WatchlistError> {
    let local = plx_plex::plex::account::discover();
    let owner = plx_plex::plex::account::owner_discover();
    let mut inner = client.watchlist_transport();
    let mut transport = move |req: &WatchRequest| {
        let mut req = req.clone();
        if let Some(rest) = req.url.strip_prefix(local.as_str()) {
            req.url = format!("{owner}{rest}");
        }
        if req.method == "PUT" && cfg!(feature = "devtriggers") && !plx_plex::plex::watchlist::live_writes_armed() {
            plx_base::eventlog::log("watchlist: PUT to the Plex Watchlist refused (dev build, live switch off)");
            return Err(WatchlistError::Refused);
        }
        inner(&req)
    };
    call(&mut transport)
}

/// Every title on the owner's Plex Watchlist, page by page ([`PLEX_PAGES`] at most).
fn plex_items(client: &AccountClient) -> Result<Vec<WatchItem>, WatchlistError> {
    let mut items = Vec::new();
    let mut start = 0u32;
    for _ in 0..PLEX_PAGES {
        let page = plex_call(client, |t| client.watchlist_page(start, PLEX_PAGE, None, t))?;
        let raw = page.raw;
        items.extend(page.items);
        start = start.saturating_add(raw);
        if raw == 0 || page.total.is_some_and(|total| start >= total) {
            break;
        }
    }
    Ok(items)
}

/// Is `hex` one of My List's ids (the shim's key, `NVIO`-prefixed), rather than a Plex one?
fn is_my_list_hex(hex: &str) -> bool {
    plx_data::watchlist::decode_hex(hex).and_then(|bytes| plx_plex::plex::rating_key_of_hex(&bytes)).is_some()
}

/// The IMDb and TMDB ids Discover knows a Plex title by (`Guid[]`: `imdb://tt…`, `tmdb://…`).
pub(crate) fn external_ids(body: &serde_json::Value) -> (Option<String>, Option<u64>) {
    let guids = body["MediaContainer"]["Metadata"][0]["Guid"].as_array().cloned().unwrap_or_default();
    let id = |prefix: &str| guids.iter().filter_map(|g| g["id"].as_str()).find_map(|g| g.strip_prefix(prefix).map(str::to_owned));
    (id("imdb://"), id("tmdb://").and_then(|t| t.parse().ok()))
}

/// The production seam for this fork: My List's storage and `find` are the shim's; the Plex
/// Watchlist's are the real provider's and the owner's Plex servers'. The captured snapshot still
/// answers the reachability/generation questions.
pub(crate) struct MyListIo {
    input: Snapshot,
}

impl MyListIo {
    pub(crate) fn new(input: Snapshot) -> Self {
        Self { input }
    }

    /// Plyńuvio: **a Plex title as a Nuvio one**, for each Plex Watchlist guid in `guids`: the
    /// title's IMDb/TMDB ids from Discover, then the shim's key for them (`Shim::title_key_for`),
    /// so a title no Plex server holds still opens, and plays from Nuvio. A title Discover does not
    /// answer for, or knows by neither id, is not matched here.
    fn nuvio_copies(&self, guids: &[String]) -> Vec<GuidMatch> {
        let Some(shim) = shim() else { return Vec::new() };
        let plex: Vec<(bool, &str, &String)> = guids.iter().filter_map(|guid| {
            let (show, hex) = guid.strip_prefix("plex://movie/").map(|hex| (false, hex))
                .or_else(|| guid.strip_prefix("plex://show/").map(|hex| (true, hex)))?;
            (hex.len() == 24 && hex.bytes().all(|b| b.is_ascii_hexdigit()) && !is_my_list_hex(hex)).then_some((show, hex, guid))
        }).collect();
        if plex.is_empty() { return Vec::new(); }
        let Some(token) = shim.account.plex_token() else { return Vec::new() };
        let client = AccountClient::new(&format!("{}-combo", plx_pmsshim::MACHINE_ID), Some(&token));
        let base = plx_plex::plex::account::discover();
        let mut out = Vec::new();
        for (show, hex, guid) in plex {
            let req = WatchRequest { method: "GET", url: format!("{base}/library/metadata/{hex}"), if_none_match: None };
            let Ok(response) = plex_call(&client, |t| t(&req)) else { continue };
            if !(200..300).contains(&response.status) { continue; }
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&response.body) else { continue };
            let (imdb, tmdb) = external_ids(&body);
            if let Some(key) = shim.title_key_for(show, imdb.as_deref(), tmdb) {
                out.push(GuidMatch {
                    guid: guid.clone(), rating_key: key.to_string(), library_section_id: None,
                    blur: None, facts: Default::default(),
                });
            }
        }
        out
    }
}

impl Reach for MyListIo {
    fn reachable(&self, server: ServerId) -> bool {
        if shim_server() == Some(server) { shim().is_some() } else { self.input.reachable(server) }
    }
    /// The owner's Plex servers, then the shim: a Plex title is looked for on a Plex server first.
    fn roster(&self) -> Vec<ServerId> {
        let shim = shim_server();
        let mut roster: Vec<ServerId> = self.input.roster().into_iter().filter(|sid| Some(*sid) != shim).collect();
        roster.extend(shim);
        roster
    }
    /// Plyńuvio: a copy on a Plex server is preferred to the Nuvio title (the owner: "play from Plex
    /// if it's on my server, otherwise from Nuvio").
    fn copy_rank(&self, server: ServerId) -> u8 {
        if shim_server() == Some(server) { 2 } else { self.input.copy_rank(server).min(1) }
    }
}

impl WatchlistIo for MyListIo {
    fn page(
        &self,
        auth: &WatchlistAuth,
        start: u32,
        size: u32,
        _: Option<&str>,
    ) -> Result<WatchPage, WatchlistError> {
        let shim = shim().ok_or(WatchlistError::Unauthorized)?;
        // Plyńuvio: the Plex Watchlist's titles first, then My List's. Either half failing leaves
        // the other; both failing is the list's answer.
        let plex = plex_client(auth).map(|client| plex_items(&client));
        let mine: Result<Vec<WatchItem>, WatchlistError> = if shim.account.signed_in() {
            // The account cache is refreshed on page 0 only, as a real provider's first page is.
            shim.my_list_entries(start == 0).map(|entries| entries.iter().map(item_of).collect()).map_err(error_of)
        } else {
            Err(WatchlistError::Unauthorized)
        };
        let all: Vec<WatchItem> = match (plex, mine) {
            (Some(Ok(plex)), Ok(mine)) => plex.into_iter().chain(mine).collect(),
            (Some(Ok(plex)), Err(_)) => plex,
            (Some(Err(e)), Ok(mine)) => {
                plx_base::eventlog::log(&format!("watchlist: the Plex Watchlist did not answer ({e:?}); My List only"));
                mine
            }
            (None, Ok(mine)) => mine,
            (Some(Err(e)), Err(_)) => return Err(e),
            (None, Err(e)) => return Err(e),
        };
        let total = u32::try_from(all.len()).unwrap_or(u32::MAX);
        let items: Vec<WatchItem> = all.into_iter().skip(start as usize).take(size as usize).collect();
        Ok(WatchPage {
            start,
            total: Some(total),
            raw: u32::try_from(items.len()).unwrap_or(0),
            items,
            etag: None,
        })
    }

    fn released(&self, auth: &WatchlistAuth) -> Result<Vec<WatchItem>, WatchlistError> {
        let shim = shim().ok_or(WatchlistError::Unauthorized)?;
        // Plyńuvio: the Plex Watchlist's released titles, then My List's.
        let plex = plex_client(auth).map(|client| plex_call(&client, |t| client.watchlist_released(t)));
        if !shim.account.signed_in() {
            return match plex { Some(result) => result, None => Err(WatchlistError::Unauthorized) };
        }
        let mut out = match plex { Some(Ok(items)) => items, _ => Vec::new() };
        let entries = shim.my_list_entries(false).map_err(error_of)?;
        let today = self.today();
        out.extend(entries
            .iter()
            .filter(|e| match (&e.release, &today) {
                (None, _) => true,
                (Some(_), None) => true,
                (Some(release), Some(today)) => release.as_str() <= today.as_str(),
            })
            .map(|e| {
                let hex = plx_plex::plex::hex_of_rating_key(e.rating_key);
                let kind = kind_of(e);
                WatchItem {
                    hex: plx_data::watchlist::encode_hex(&hex),
                    guid: guid_of(&hex, kind),
                    kind: Some(kind),
                    ..WatchItem::default()
                }
            }));
        Ok(out)
    }

    fn write(&self, auth: &WatchlistAuth, hex: &str, intent: Intent) -> Result<(), WatchlistError> {
        // Plyńuvio: a Plex title's id goes to the Plex Watchlist; a Nuvio title's to My List.
        if !is_my_list_hex(hex) {
            let client = plex_client(auth).ok_or(WatchlistError::Unauthorized)?;
            return plex_call(&client, |t| match intent {
                Intent::Add => client.watchlist_add(hex, t),
                Intent::Remove => client.watchlist_remove(hex, t),
            });
        }
        let shim = shim().ok_or(WatchlistError::Unauthorized)?;
        let bytes = plx_data::watchlist::decode_hex(hex).ok_or(WatchlistError::BadRequest)?;
        let key = plx_plex::plex::rating_key_of_hex(&bytes).ok_or(WatchlistError::BadRequest)?;
        shim.set_my_list_saved(key, matches!(intent, Intent::Add))
            .map_err(error_of)
    }

    fn find(
        &self,
        server: ServerId,
        kind: GuidKind,
        guids: &[String],
    ) -> Result<Vec<GuidMatch>, GuidLookupError> {
        let is_mine = |guid: &&String| guid.rsplit('/').next().is_some_and(is_my_list_hex);
        if shim_server() != Some(server) {
            // Plyńuvio: a Plex server holds Plex titles; My List's ids are the shim's alone.
            let plex: Vec<String> = guids.iter().filter(|g| !is_mine(g)).cloned().collect();
            if plex.is_empty() { return Ok(Vec::new()); }
            return plx_plex::plex::KeyedClients::new(&self.input.keys, plx_plex::plex::client_for).client(server)
                .ok_or(GuidLookupError::Unanswered)?.find_by_guids(kind, &plex);
        }
        // The held copy's ground colours (see `entry_blur`): read from the account cache the
        // way `page` reads it, so a title the list does not currently hold lends no colours
        // and its tile keeps the flat ground, exactly as an upstream row with no envelope.
        let blur_by_key = shim()
            .and_then(|s| s.my_list_entries(false).ok())
            .map(|entries| entry_blur(&entries))
            .unwrap_or_default();
        let mut found = self.nuvio_copies(guids);
        for guid in guids {
            let tail = guid
                .strip_prefix("plex://movie/")
                .or_else(|| guid.strip_prefix("plex://show/"));
            let Some(hex) = tail.and_then(plx_data::watchlist::decode_hex) else {
                continue;
            };
            let Some(key) = plx_plex::plex::rating_key_of_hex(&hex) else {
                continue;
            };
            found.push(GuidMatch {
                guid: guid.clone(),
                rating_key: key.to_string(),
                library_section_id: None,
                blur: blur_by_key.get(&key).copied(),
                facts: Default::default(),
            });
        }
        Ok(found)
    }

    fn roster_gen(&self) -> u32 {
        self.input.roster_gen
    }

    fn facts_gen(&self) -> u32 {
        self.input.facts_gen
    }
    fn today(&self) -> Option<String> {
        self.input.today.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plyńuvio: Discover names a Plex title's IMDb and TMDB ids in `Guid[]`; either may be absent.
    #[test]
    fn a_plex_titles_external_ids_come_from_its_guid_list() {
        let body = serde_json::json!({"MediaContainer": {"Metadata": [{"Guid": [
            {"id": "imdb://tt0133093"}, {"id": "tmdb://603"}, {"id": "tvdb://1"}]}]}});
        assert_eq!(external_ids(&body), (Some("tt0133093".into()), Some(603)));
        let none = serde_json::json!({"MediaContainer": {"Metadata": [{"title": "x"}]}});
        assert_eq!(external_ids(&none), (None, None));
        assert_eq!(external_ids(&serde_json::json!({})), (None, None));
    }

    /// Plyńuvio: My List's ids are the shim's keys (`NVIO`-prefixed); a Plex Watchlist id is not, so
    /// a write by it goes to the Plex Watchlist.
    #[test]
    fn my_lists_ids_are_told_from_plex_ones() {
        let mine = plx_data::watchlist::encode_hex(&plx_plex::plex::hex_of_rating_key(10_069));
        assert!(is_my_list_hex(&mine));
        assert!(!is_my_list_hex("5d776b9ad2ad9800204a5c8b"));
        assert!(!is_my_list_hex("not-hex"));
    }

    #[test]
    fn a_shim_key_is_the_watchlist_identity() {
        let key = 10_069i64;
        let hex = plx_plex::plex::hex_of_rating_key(key);
        assert_eq!(plx_plex::plex::rating_key_of_hex(&hex), Some(key));
        assert_eq!(
            guid_of(&hex, WatchKind::Movie),
            "plex://movie/4e56494f0000000000002755"
        );
        assert_eq!(
            guid_of(&hex, WatchKind::Show),
            "plex://show/4e56494f0000000000002755"
        );
        let back = plx_data::watchlist::decode_hex(&guid_of(&hex, WatchKind::Movie)[13..])
            .expect("decodes");
        assert_eq!(back, hex);
    }

    /// The match lends the held copy its UltraBlur corners from the entry's poster — the
    /// colours its shim row stamps — so the Watchlist ground can key on the focused tile.
    #[test]
    fn entry_blur_keys_each_titles_corners_by_its_rating_key() {
        let entry = plx_pmsshim::shim_pms::MyListEntry {
            rating_key: 10_069,
            type_: "movie".into(),
            id: "tmdb:603".into(),
            title: "T".into(),
            year: None,
            release: None,
            rating: None,
            thumb: "https://addon/poster.jpg".into(),
        };
        let blur = entry_blur(std::slice::from_ref(&entry));
        assert_eq!(
            blur.get(&10_069).copied(),
            Some(plx_pmsshim::shim_pms::blur_corners("https://addon/poster.jpg")),
        );
        assert_eq!(blur.get(&42), None, "a title the list does not hold lends no colours");
    }

    #[test]
    fn an_empty_guid_or_foreign_hex_finds_nothing() {
        assert_eq!(plx_plex::plex::rating_key_of_hex(&[0u8; 12]), None);
        assert_eq!(plx_data::watchlist::decode_hex("not-a-catalog-id"), None);
    }

    #[test]
    fn kind_maps_series_to_show() {
        let entry = plx_pmsshim::shim_pms::MyListEntry {
            rating_key: 1,
            type_: "series".into(),
            id: "tt1".into(),
            title: "T".into(),
            year: None,
            release: None,
            rating: None,
            thumb: String::new(),
        };
        assert_eq!(kind_of(&entry), WatchKind::Show);
        assert_eq!(item_of(&entry).kind, Some(WatchKind::Show));
        assert!(item_of(&entry).guid.starts_with("plex://show/"));
    }
}

#[cfg(test)]
mod io_contract_tests {
    use super::*;
    use plx_data::stores::watchlist_job::SnapshotData;

    fn io() -> MyListIo {
        MyListIo::new(SnapshotData::default().into())
    }

    fn auth() -> WatchlistAuth {
        WatchlistAuth {
            client_id: "cid".into(),
            credential: "cred".into(),
            user: Default::default(),
            generation: 1,
        }
    }

    #[test]
    fn without_a_shim_every_list_operation_is_unauthorized() {
        if shim().is_some() {
            return; // another test in this process booted a shim
        }
        let io = io();
        let auth = auth();
        assert!(matches!(io.page(&auth, 0, 10, None), Err(WatchlistError::Unauthorized)));
        assert!(matches!(io.released(&auth), Err(WatchlistError::Unauthorized)));
        let hex = plx_data::watchlist::encode_hex(&plx_plex::plex::hex_of_rating_key(42));
        assert!(matches!(io.write(&auth, &hex, Intent::Add), Err(WatchlistError::Unauthorized)));
        // Plyńuvio: another server is a Plex server, asked for Plex guids; none is registered here,
        // so the lookup has no answer (upstream's empty list was for a shim-only roster).
        assert!(matches!(io.find(ServerId::default(), GuidKind::Movie, &["plex://movie/x".into()]),
            Err(GuidLookupError::Unanswered)));
    }

    #[test]
    fn error_codes_map_to_the_watchlist_error_vocabulary() {
        assert!(matches!(error_of(plx_stremio::model::Error::Status(401)), WatchlistError::Unauthorized));
        assert!(matches!(error_of(plx_stremio::model::Error::Status(404)), WatchlistError::NotFound));
        assert!(matches!(error_of(plx_stremio::model::Error::Status(503)), WatchlistError::Other(503)));
        assert!(matches!(error_of(plx_stremio::model::Error::Network), WatchlistError::Transport));
        assert!(matches!(error_of(plx_stremio::model::Error::Parse("x".into())), WatchlistError::Transport));
    }

    #[test]
    fn reachability_names_only_the_shim_server() {
        if shim().is_some() {
            return;
        }
        let io = io();
        let foreign = ServerId::default();
        assert!(!io.reachable(foreign));
        assert!(io.roster().is_empty());
        // Plyńuvio: a Plex server's copy ranks 1 (it plays from Plex); the shim's ranks 2.
        assert_eq!(io.copy_rank(foreign), 1);
        assert_eq!(io.roster_gen(), 0);
        assert_eq!(io.facts_gen(), 0);
        assert_eq!(io.today(), None);
    }

    #[test]
    fn canonical_hex_passes_through_without_a_shim() {
        if shim().is_some() {
            return;
        }
        let hex = plx_plex::plex::hex_of_rating_key(1234);
        assert_eq!(canonical_hex(hex), hex);
    }
}
