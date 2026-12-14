//! Plyńuvio: **Plex Discover rows on Home.** The owner's Plex account offers discovery rows for the
//! services they chose on plex.tv ("Trending on Your Services", "Most Watchlisted This Week",
//! "Recommended on Your Services", "Trending on Netflix" and so on); Lume's Spotlight reads the same
//! rows. Here they stand as Home catalogues beside the addons' own, listed in Settings > Home
//! catalogues under the source "Plex Discover", ordered and hidden like any other.
//!
//! **What a title opens.** A Discover title is a Plex title: its record names its IMDb and TMDB ids,
//! so the row lists it as the Nuvio title for those ids (Nuvio's streams, Nuvio's mark). When one of
//! the owner's Plex servers holds it, the row lists that server's own item instead, marked with the
//! server's machine id ([`COPY_SERVER`]); the app files such an item under that server, so it wears
//! the Plex mark and opens and plays from Plex.
//!
//! **What is read, and with what.** Everything here is read with the owner's Plex token (the
//! `plex-token` file `shim_plex` reads) from the Discover base the app hands over in
//! [`crate::Config::owner_discover`]; without either there are no Discover rows and nothing is
//! asked. The token is never logged. Rows other than the cross-service and per-service trending
//! ones (seasonal lists like "Santa's Nice List") are offered switched off ([`default_off`]);
//! trailer and clip rows are not offered (nothing here plays them).

use plx_stremio::model::{Fetch, MetaPreview};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Every Discover catalogue key starts so.
pub const PREFIX: &str = "plex-discover/";
/// A row offered switched on.
const ROW: &str = "plex-discover/row/";
/// A row offered switched off until the owner turns it on.
const EXTRA: &str = "plex-discover/extra/";
/// The source the rows are listed under in Settings > Home catalogues.
pub const SOURCE: &str = "Plex Discover";
/// The catalogue type: a Discover row mixes films and series, so no Library section lists it.
pub const TYPE: &str = "mixed";
/// The field a row item carries when it is a Plex server's own copy: that server's machine id.
pub const COPY_SERVER: &str = "plynuvioServer";

/// The cross-service rows, in the order they stand.
const CROSS: [&str; 3] = ["home.trending-for-you", "home.top_watchlisted", "home.recommended-on-services"];
/// Services whose trending row is asked for even when the account does not list it.
const WANTED: [(&str, &str); 2] = [("netflix", "Trending on Netflix"), ("appletv", "Trending on Apple TV")];
/// How long the list of rows is reused before it is asked for again.
const LIST_FRESH: Duration = Duration::from_secs(30 * 60);
/// How long a server's answer about which titles it holds is reused.
const COPIES_FRESH: Duration = Duration::from_secs(10 * 60);
/// Guids one request to a Plex server asks about (the app's own lookup asks as many).
const GUIDS_PER_ASK: usize = 20;
/// Discover records read at once while a row's titles are matched to their ids.
const LOOKUPS_AT_ONCE: usize = 6;
/// Redirects one Discover read follows (Discover redirects a row to add the account's services).
const REDIRECT_HOPS: usize = 3;
/// The most one Discover answer may weigh.
const BODY_CEILING: usize = 8 << 20;

/// Is `key` a Discover catalogue's?
pub fn is_key(key: &str) -> bool {
    key.starts_with(PREFIX)
}

/// Is `key` a Discover row that stands switched off until the owner turns it on?
pub fn default_off(key: &str) -> bool {
    key.starts_with(EXTRA)
}

/// One Discover row: Plex's `hubIdentifier`, its title, the path its titles are read from, and
/// whether it is offered switched off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub path: String,
    pub extra: bool,
}

impl Row {
    /// The row's catalogue key.
    pub fn key(&self) -> String {
        format!("{}{}", if self.extra { EXTRA } else { ROW }, self.id)
    }
}

/// A hub path Discover may be asked for: under `/hubs/sections/home/`, short, plain characters.
fn safe_path(path: &str) -> bool {
    const HOME: &str = "/hubs/sections/home/";
    path.starts_with(HOME)
        && path.len() <= 120
        && path[HOME.len()..].chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
}

/// **The rows offered, in order**, from Discover's home hub list: the cross-service rows, then
/// trending on Netflix and Apple TV (asked for even when unlisted), on every other listed service,
/// then the other lists (seasonal and the like), offered switched off. Trailer and clip rows are
/// left out.
pub fn rows_of(home: &Value) -> Vec<Row> {
    let hubs = home["MediaContainer"]["Hub"].as_array().cloned().unwrap_or_default();
    let listed = |hub: &Value, extra: bool| -> Option<Row> {
        let path = hub["key"].as_str().filter(|path| safe_path(path))?;
        let id = hub["hubIdentifier"].as_str().filter(|id| !id.is_empty())?;
        let title = hub["title"].as_str().filter(|title| !title.trim().is_empty())?;
        Some(Row { id: id.to_owned(), title: title.to_owned(), path: path.to_owned(), extra })
    };
    let by_id = |id: &str| hubs.iter().find(|hub| hub["hubIdentifier"].as_str() == Some(id));
    let trend = |id: &str| id.starts_with("home.trend-");
    let mut rows: Vec<Row> = CROSS.iter().filter_map(|id| by_id(id)).filter_map(|hub| listed(hub, false)).collect();
    for (platform, title) in WANTED {
        let id = format!("home.trend-{platform}");
        rows.push(by_id(&id).and_then(|hub| listed(hub, false)).unwrap_or(Row {
            path: format!("/hubs/sections/home/trend-{platform}"),
            id,
            title: title.to_owned(),
            extra: false,
        }));
    }
    for hub in &hubs {
        let Some(id) = hub["hubIdentifier"].as_str() else { continue };
        if trend(id) && !rows.iter().any(|row| row.id == id) {
            rows.extend(listed(hub, false));
        }
    }
    for hub in &hubs {
        let Some(id) = hub["hubIdentifier"].as_str() else { continue };
        let known = CROSS.contains(&id) || trend(id) || rows.iter().any(|row| row.id == id);
        let plays_nowhere = id.contains("trailer") || hub["type"].as_str() == Some("clip");
        if !known && !plays_nowhere {
            rows.extend(listed(hub, true));
        }
    }
    rows
}

/// The IMDb and TMDB ids a Discover record knows a title by (`Guid[]`: `imdb://tt…`, `tmdb://…`).
pub fn external_ids(item: &Value) -> (Option<String>, Option<u64>) {
    let guids = item["Guid"].as_array().cloned().unwrap_or_default();
    let id = |prefix: &str| guids.iter().filter_map(|g| g["id"].as_str()).find_map(|g| g.strip_prefix(prefix).map(str::to_owned));
    let imdb = id("imdb://").filter(|tt| tt.starts_with("tt") && tt.len() <= 16 && tt[2..].bytes().all(|b| b.is_ascii_digit()));
    (imdb, id("tmdb://").and_then(|t| t.parse().ok()))
}

/// A row item's kind (`movie` or `series`) and Discover id, when it is a film or a series.
fn kind_and_hex(item: &Value) -> Option<(&'static str, String)> {
    let kind = match item["type"].as_str()? {
        "movie" => "movie",
        "show" => "series",
        _ => return None,
    };
    let hex = item["ratingKey"].as_str().filter(|hex| !hex.is_empty() && hex.len() <= 40 && hex.bytes().all(|b| b.is_ascii_alphanumeric()))?;
    Some((kind, hex.to_owned()))
}

/// **A Discover item as the Nuvio title it names**: the IMDb id when it has one, else the TMDB id,
/// with its title, year, poster and Plex guid. `None` for an item that is neither a film nor a
/// series, or that names neither id.
pub fn preview_of(item: &Value, ids: &(Option<String>, Option<u64>)) -> Option<MetaPreview> {
    let (kind, _) = kind_and_hex(item)?;
    let id = ids.0.clone().or_else(|| ids.1.map(|tmdb| format!("tmdb:{tmdb}")))?;
    let text = |name: &str| item[name].as_str().filter(|s| !s.trim().is_empty()).map(str::to_owned);
    Some(MetaPreview {
        id,
        type_: kind.to_owned(),
        name: text("title")?,
        poster: text("thumb").filter(|url| url.starts_with("https://")),
        background: text("art").filter(|url| url.starts_with("https://")),
        description: text("summary"),
        release_info: item["year"].as_i64().map(|year| year.to_string()),
        plex_guid: text("guid").filter(|guid| guid.starts_with("plex://")),
        ..MetaPreview::default()
    })
}

/// Where a Discover redirect to `location` goes, when it stays on `base`'s host: a path on it, or
/// an absolute URL under it. `None` for anywhere else, or no location.
fn same_host_target(base: &str, location: Option<&str>) -> Option<String> {
    let location = location?.trim();
    if location.starts_with('/') && !location.starts_with("//") { return Some(format!("{base}{location}")); }
    location.strip_prefix(base).filter(|rest| rest.starts_with('/')).map(|_| location.to_owned())
}

/// The request headers for a read made with the owner's token.
fn headers(token: &str) -> Vec<String> {
    vec![
        "Accept: application/json".to_owned(),
        format!("X-Plex-Token: {token}"),
        format!("X-Plex-Client-Identifier: {}-combo", crate::shim_core::MACHINE_ID),
        "X-Plex-Product: Plynuvio".to_owned(),
    ]
}

/// What failed, without the URL (it can name a server's address) or anything the token is in.
fn failure(error: &plx_stremio::model::Error) -> String {
    match error {
        plx_stremio::model::Error::Status(code) => format!("HTTP {code}"),
        _ => "network or parse failure".to_owned(),
    }
}

/// The places to try a Plex server at, from its plex.tv resource record: each local address over
/// plain http first (the household's own network), then the record's own https addresses, never
/// a relay.
pub fn server_bases(record: &Value) -> Vec<String> {
    let connections = record["connections"].as_array().cloned().unwrap_or_default();
    let direct = |c: &&Value| !c["relay"].as_bool().unwrap_or(false);
    let mut bases: Vec<String> = connections.iter().filter(direct).filter(|c| c["local"].as_bool().unwrap_or(false))
        .filter_map(|c| Some(format!("http://{}:{}", c["address"].as_str()?, c["port"].as_u64()?))).collect();
    bases.extend(connections.iter().filter(direct).filter_map(|c| c["uri"].as_str().map(str::to_owned)));
    bases.dedup();
    bases
}

/// The Discover rows and their reads, shared by the shim's request threads.
pub struct Discover {
    base: Option<String>,
    list: Mutex<Option<(Instant, Vec<Row>)>>,
    /// Discover id → the title's (IMDb, TMDB) ids; a title's ids never change.
    ids: Mutex<HashMap<String, (Option<String>, Option<u64>)>>,
    /// Plex guid → (when asked, the server's own item for it, or none).
    copies: Mutex<HashMap<String, (Instant, Option<Value>)>>,
    /// A server's machine id → the address that last answered.
    reached: Mutex<HashMap<String, String>>,
    /// Told when a read changes the rows offered (Settings > Home catalogues lays its list out
    /// again). Called on the thread that read them, never holding a lock of this module's.
    on_change: Mutex<Option<std::sync::Arc<dyn Fn() + Send + Sync>>>,
}

impl Discover {
    /// `base` is the owner's Discover base (`Config::owner_discover`); `None` turns the rows off.
    pub fn new(base: Option<String>) -> Discover {
        Discover { base: base.map(|b| b.trim_end_matches('/').to_owned()), list: Mutex::new(None), ids: Mutex::default(),
            copies: Mutex::default(), reached: Mutex::default(), on_change: Mutex::new(None) }
    }

    /// Call `hook` whenever a read changes the rows offered.
    pub fn on_change(&self, hook: std::sync::Arc<dyn Fn() + Send + Sync>) {
        *self.on_change.lock().unwrap_or_else(|e| e.into_inner()) = Some(hook);
    }

    /// GET `path` on the Discover base. **Discover redirects a row** to add the services the
    /// account chose (`HTTP 302`), so a redirect is followed, [`REDIRECT_HOPS`] at most, and only on
    /// the same host: the token never goes anywhere else (Lume's Spotlight follows them the same way).
    fn get(&self, token: &str, path: &str) -> Result<Value, String> {
        let base = self.base.as_deref().ok_or_else(|| "no Discover base".to_owned())?;
        plx_net::net::global_init();
        let mut url = format!("{base}{path}");
        for _ in 0..=REDIRECT_HOPS {
            let resp = plx_net::net::request_result(&url, &headers(token), "GET", None, plx_stremio::addon_http::CONTROL,
                false, Some(BODY_CEILING), None).map_err(|_| "network failure".to_owned())?;
            if (300..400).contains(&resp.status) {
                url = same_host_target(base, resp.location.as_deref())
                    .ok_or_else(|| format!("HTTP {} to another host", resp.status))?;
                continue;
            }
            if !resp.ok() { return Err(format!("HTTP {}", resp.status)); }
            return serde_json::from_slice(&resp.body).map_err(|_| "parse failure".to_owned());
        }
        Err("too many redirects".to_owned())
    }

    /// The rows offered, read again once [`LIST_FRESH`] has passed; the last list (or none) when
    /// Discover does not answer. No token or no base: none, and nothing is asked.
    pub fn rows(&self, token: Option<&str>) -> Vec<Row> {
        let held = self.list.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some((at, rows)) = &held {
            if at.elapsed() < LIST_FRESH { return rows.clone(); }
        }
        let Some(token) = token.filter(|_| self.base.is_some()) else { return Vec::new() };
        match self.get(token, "/hubs/sections/home") {
            Ok(home) => {
                let rows = rows_of(&home);
                eprintln!("plynuvio: Plex Discover offers {} row(s)", rows.len());
                *self.list.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), rows.clone()));
                if held.map(|(_, before)| before) != Some(rows.clone()) {
                    let hook = self.on_change.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    if let Some(hook) = hook { hook(); }
                }
                rows
            }
            Err(kind) => {
                eprintln!("plynuvio: Plex Discover rows failed ({kind}); keeping the last list");
                // Asked again at the next read, not every request until then: keep the old list
                // fresh for a minute.
                let rows = held.map(|(_, rows)| rows).unwrap_or_default();
                let retry = Instant::now().checked_sub(LIST_FRESH - Duration::from_secs(60)).unwrap_or_else(Instant::now);
                *self.list.lock().unwrap_or_else(|e| e.into_inner()) = Some((retry, rows.clone()));
                rows
            }
        }
    }

    /// The rows held now, with no read: what Settings lists before Home first asked.
    pub fn held_rows(&self) -> Vec<Row> {
        self.list.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(_, rows)| rows.clone()).unwrap_or_default()
    }

    /// **One page of the row `key`**: its titles as Nuvio titles. A Discover hub is one page, so a
    /// page past the first is empty. A title whose record names no IMDb or TMDB id is left out.
    pub fn page(&self, key: &str, skip: u32, token: Option<&str>) -> Fetch<MetaPreview> {
        if skip > 0 { return Fetch::ok(Vec::new(), 1, 1); }
        let Some(token) = token else { return Fetch::with_fault(Vec::new(), 0, 1) };
        let Some(row) = self.rows(Some(token)).into_iter().find(|row| row.key() == key) else {
            return Fetch::ok(Vec::new(), 1, 1);
        };
        let list = match self.get(token, &format!("{}?includeGuids=1", row.path)) {
            Ok(list) => list,
            Err(kind) => {
                eprintln!("plynuvio: Plex Discover row {} failed ({kind})", row.id);
                return Fetch::with_fault(Vec::new(), 0, 1);
            }
        };
        let items: Vec<Value> = list["MediaContainer"]["Metadata"].as_array().cloned().unwrap_or_default()
            .into_iter().filter(|item| kind_and_hex(item).is_some()).collect();
        self.learn_ids(token, &items);
        let ids = self.ids.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let rows: Vec<MetaPreview> = items.iter().filter_map(|item| {
            let (_, hex) = kind_and_hex(item)?;
            preview_of(item, ids.get(&hex)?)
        }).collect();
        Fetch::ok(rows, 1, 1)
    }

    /// Learn the ids of `items`: from their own `Guid[]` when the row carried it, else from each
    /// title's Discover record, [`LOOKUPS_AT_ONCE`] at a time.
    fn learn_ids(&self, token: &str, items: &[Value]) {
        let mut wanted = Vec::new();
        {
            let mut ids = self.ids.lock().unwrap_or_else(|e| e.into_inner());
            for item in items {
                let Some((_, hex)) = kind_and_hex(item) else { continue };
                if ids.contains_key(&hex) { continue; }
                let own = external_ids(item);
                if own.0.is_some() || own.1.is_some() { ids.insert(hex, own); } else { wanted.push(hex); }
            }
        }
        for batch in wanted.chunks(LOOKUPS_AT_ONCE) {
            let found: Vec<(String, (Option<String>, Option<u64>))> = std::thread::scope(|s| {
                let asks: Vec<_> = batch.iter().map(|hex| s.spawn(move || {
                    let record = self.get(token, &format!("/library/metadata/{hex}")).ok()?;
                    Some((hex.clone(), external_ids(&record["MediaContainer"]["Metadata"][0])))
                })).collect();
                asks.into_iter().filter_map(|ask| ask.join().ok().flatten()).collect()
            });
            self.ids.lock().unwrap_or_else(|e| e.into_inner()).extend(found);
        }
    }

    /// **The owner's Plex servers' own items for `wanted`** (`(kind, plex guid)`, kind `movie` or
    /// `series`), each marked with its server's machine id ([`COPY_SERVER`]). A server's answer is
    /// reused for [`COPIES_FRESH`]; a server that does not answer holds nothing this time.
    pub fn copies(&self, wanted: &[(String, String)], servers: &[Value]) -> HashMap<String, Value> {
        let mut out = HashMap::new();
        let mut ask: Vec<(String, String)> = Vec::new();
        {
            let held = self.copies.lock().unwrap_or_else(|e| e.into_inner());
            for (kind, guid) in wanted {
                match held.get(guid) {
                    Some((at, copy)) if at.elapsed() < COPIES_FRESH => { if let Some(copy) = copy { out.insert(guid.clone(), copy.clone()); } }
                    _ => if !ask.iter().any(|(_, g)| g == guid) { ask.push((kind.clone(), guid.clone())) },
                }
            }
        }
        if ask.is_empty() || servers.is_empty() { return out; }
        let mut found: HashMap<String, Value> = HashMap::new();
        for record in servers {
            let (Some(machine), Some(token)) = (record["clientIdentifier"].as_str(), record["accessToken"].as_str()) else { continue };
            for kind in ["movie", "series"] {
                let guids: Vec<&String> = ask.iter().filter(|(k, g)| k == kind && !found.contains_key(g)).map(|(_, g)| g).collect();
                for chunk in guids.chunks(GUIDS_PER_ASK) {
                    let joined = chunk.iter().map(|g| crate::shim_http::pct_encode(g)).collect::<Vec<_>>().join(",");
                    let path = format!("/library/all?type={}&guid={joined}", if kind == "movie" { 1 } else { 2 });
                    let Some(answer) = self.ask_server(machine, token, record, &path) else { break };
                    for item in answer["MediaContainer"]["Metadata"].as_array().into_iter().flatten() {
                        let Some(guid) = item["guid"].as_str() else { continue };
                        if chunk.iter().any(|g| g.as_str() == guid) && item["ratingKey"].as_str().is_some_and(|rk| !rk.is_empty()) {
                            let mut copy = item.clone();
                            copy[COPY_SERVER] = Value::String(machine.to_owned());
                            found.entry(guid.to_owned()).or_insert(copy);
                        }
                    }
                }
            }
        }
        let now = Instant::now();
        let mut held = self.copies.lock().unwrap_or_else(|e| e.into_inner());
        for (_, guid) in ask {
            let copy = found.remove(&guid);
            if let Some(copy) = &copy { out.insert(guid.clone(), copy.clone()); }
            held.insert(guid, (now, copy));
        }
        out
    }

    /// GET `path` on one Plex server: at the address that last answered, else each of
    /// [`server_bases`] in turn. `None` when none answers.
    fn ask_server(&self, machine: &str, token: &str, record: &Value, path: &str) -> Option<Value> {
        let last = self.reached.lock().unwrap_or_else(|e| e.into_inner()).get(machine).cloned();
        let mut bases = server_bases(record);
        if let Some(last) = last { bases.retain(|b| *b != last); bases.insert(0, last); }
        let headers = vec!["Accept: application/json".to_owned(), format!("X-Plex-Token: {token}")];
        for base in bases {
            match plx_stremio::addon_http::request_json(&format!("{base}{path}"), "GET", &headers, None, plx_stremio::addon_http::within_ms(4000)) {
                Ok(answer) => {
                    self.reached.lock().unwrap_or_else(|e| e.into_inner()).insert(machine.to_owned(), base);
                    return Some(answer);
                }
                Err(error) => eprintln!("plynuvio: a Plex server did not answer a Discover lookup ({})", failure(&error)),
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn home() -> Value {
        json!({"MediaContainer": {"Hub": [
            {"hubIdentifier": "home.recently-released-trailers", "key": "/hubs/sections/home/recently-released-trailers", "title": "New Trailers"},
            {"hubIdentifier": "home.top_watchlisted", "key": "/hubs/sections/home/top_watchlisted", "title": "Most Watchlisted This Week"},
            {"hubIdentifier": "home.trending-for-you", "key": "/hubs/sections/home/trending-for-you", "title": "Trending on Your Services"},
            {"hubIdentifier": "home.trend-amazon-prime-video", "key": "/hubs/sections/home/trend-amazon-prime-video", "title": "Trending on Prime Video"},
            {"hubIdentifier": "home.trend-netflix", "key": "/hubs/sections/home/trend-netflix", "title": "Trending on Netflix"},
            {"hubIdentifier": "home.recommended-on-services", "key": "/hubs/sections/home/recommended-on-services", "title": "Recommended on Your Services"},
            {"hubIdentifier": "home.new-for-you", "key": "https://elsewhere.example/x", "title": "New on Your Services"},
            {"hubIdentifier": "home.festive-favorites", "key": "/hubs/sections/home/festive-favorites", "title": "Santa’s Nice List"},
            {"hubIdentifier": "home.some-clips", "key": "/hubs/sections/home/some-clips", "title": "Clips", "type": "clip"}
        ]}})
    }

    /// The cross-service rows lead, then trending on Netflix and Apple TV (asked for when the
    /// account lists neither), then every other listed service; a seasonal list follows switched
    /// off; trailers, clips and a row read from another host are not offered.
    #[test]
    fn the_rows_offered_lead_with_the_cross_service_ones_and_switch_seasonal_lists_off() {
        let rows = rows_of(&home());
        let ids: Vec<(&str, bool)> = rows.iter().map(|row| (row.id.as_str(), row.extra)).collect();
        assert_eq!(ids, [
            ("home.trending-for-you", false), ("home.top_watchlisted", false), ("home.recommended-on-services", false),
            ("home.trend-netflix", false), ("home.trend-appletv", false), ("home.trend-amazon-prime-video", false),
            ("home.festive-favorites", true),
        ]);
        let apple = &rows[4];
        assert_eq!((apple.path.as_str(), apple.title.as_str()), ("/hubs/sections/home/trend-appletv", "Trending on Apple TV"));
        assert_eq!(rows[0].key(), "plex-discover/row/home.trending-for-you");
        assert!(default_off(&rows[6].key()) && !default_off(&rows[0].key()));
        assert!(rows.iter().all(|row| is_key(&row.key())));
        assert!(rows_of(&json!({})).iter().all(|row| row.id.starts_with("home.trend-")), "an empty answer offers only the asked-for services");
    }

    /// A title is listed by its IMDb id, else its TMDB id; a season, an episode or a title with
    /// neither id is not listed.
    #[test]
    fn a_discover_title_is_listed_by_its_imdb_id_else_its_tmdb_id() {
        let item = json!({"type": "movie", "ratingKey": "5d776b9ad2ad9800204a5c8b", "guid": "plex://movie/5d776b9ad2ad9800204a5c8b",
            "title": "The Matrix", "year": 1999, "thumb": "https://image.tmdb.org/t/p/original/a.jpg",
            "Guid": [{"id": "imdb://tt0133093"}, {"id": "tmdb://603"}]});
        let ids = external_ids(&item);
        assert_eq!(ids, (Some("tt0133093".into()), Some(603)));
        let p = preview_of(&item, &ids).unwrap();
        assert_eq!((p.id.as_str(), p.type_.as_str(), p.name.as_str(), p.release_info.as_deref()), ("tt0133093", "movie", "The Matrix", Some("1999")));
        assert_eq!(p.plex_guid.as_deref(), Some("plex://movie/5d776b9ad2ad9800204a5c8b"));
        assert_eq!(preview_of(&item, &(None, Some(603))).unwrap().id, "tmdb:603");
        assert!(preview_of(&item, &(None, None)).is_none());
        let show = json!({"type": "show", "ratingKey": "abc", "title": "Severance"});
        assert_eq!(preview_of(&show, &(Some("tt11280740".into()), None)).unwrap().type_, "series");
        assert!(preview_of(&json!({"type": "episode", "ratingKey": "abc", "title": "x"}), &(Some("tt1".into()), None)).is_none());
        assert_eq!(external_ids(&json!({"Guid": [{"id": "imdb://nope"}]})), (None, None));
    }

    /// A Discover redirect is followed only on the same host.
    #[test]
    fn a_redirect_is_followed_only_on_the_same_host() {
        let base = "https://discover.example";
        assert_eq!(same_host_target(base, Some("/hubs/sections/home/x?providers=a")).as_deref(), Some("https://discover.example/hubs/sections/home/x?providers=a"));
        assert_eq!(same_host_target(base, Some("https://discover.example/y")).as_deref(), Some("https://discover.example/y"));
        assert_eq!(same_host_target(base, Some("https://discover.example.evil/y")), None);
        assert_eq!(same_host_target(base, Some("https://elsewhere.example/y")), None);
        assert_eq!(same_host_target(base, Some("//elsewhere.example/y")), None);
        assert_eq!(same_host_target(base, None), None);
    }

    /// A server is tried at its local addresses over plain http first, then at its own https
    /// addresses, never through a relay.
    #[test]
    fn a_server_is_tried_on_the_household_network_first_and_never_through_a_relay() {
        let record = json!({"connections": [
            {"protocol": "https", "address": "10.0.0.5", "port": 32400, "uri": "https://10-0-0-5.x.plex.direct:32400", "local": true},
            {"protocol": "https", "address": "1.2.3.4", "port": 32400, "uri": "https://1-2-3-4.x.plex.direct:32400", "local": false},
            {"protocol": "https", "address": "5.6.7.8", "port": 443, "uri": "https://relay.example:443", "local": false, "relay": true}
        ]});
        assert_eq!(server_bases(&record), ["http://10.0.0.5:32400", "https://10-0-0-5.x.plex.direct:32400", "https://1-2-3-4.x.plex.direct:32400"]);
    }

    /// A loopback server answering each path in `routes` (by its path and query) with its body,
    /// and anything else with a 404, for as long as the test runs.
    fn serve(routes: Vec<(&'static str, Value)>) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let target = head.split_whitespace().nth(1).unwrap_or("").to_owned();
                let (status, body) = routes.iter().find(|(path, _)| *path == target)
                    .map_or((404, "{}".to_owned()), |(_, body)| (200, body.to_string()));
                // A route whose body is `{"redirect": "<location>"}` answers with a 302 there.
                let (status, extra, body) = match serde_json::from_str::<Value>(&body).ok().and_then(|v| v["redirect"].as_str().map(str::to_owned)) {
                    Some(location) => (302, format!("Location: {location}\r\n"), String::new()),
                    None => (status, String::new(), body),
                };
                let resp = format!("HTTP/1.1 {status} X\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        format!("http://{addr}")
    }

    /// **A row read end to end**: the rows offered, one row's titles as Nuvio titles (one by the
    /// ids its row carried, one by its own Discover record), and a server's own copy of a title,
    /// marked with the server's machine id.
    #[test]
    fn a_row_lists_its_titles_as_nuvio_titles_and_finds_a_servers_own_copy() {
        plx_net::net::global_init();
        let discover = serve(vec![
            ("/hubs/sections/home", json!({"MediaContainer": {"Hub": [
                {"hubIdentifier": "home.trending-for-you", "key": "/hubs/sections/home/trending-for-you", "title": "Trending on Your Services"}]}})),
            ("/hubs/sections/home/trending-for-you?includeGuids=1", json!({"redirect": "/hubs/sections/home/trending-for-you?includeGuids=1&providers=netflix"})),
            ("/hubs/sections/home/trending-for-you?includeGuids=1&providers=netflix", json!({"MediaContainer": {"Metadata": [
                {"type": "movie", "ratingKey": "aaa", "guid": "plex://movie/aaa", "title": "Film A", "year": 2024,
                 "Guid": [{"id": "imdb://tt0000001"}]},
                {"type": "show", "ratingKey": "bbb", "guid": "plex://show/bbb", "title": "Show B"},
                {"type": "episode", "ratingKey": "ccc", "title": "An episode"}]}})),
            ("/library/metadata/bbb", json!({"MediaContainer": {"Metadata": [{"Guid": [{"id": "tmdb://42"}]}]}})),
        ]);
        let d = Discover::new(Some(format!("{discover}/")));
        let rows = d.rows(Some("token"));
        assert_eq!(rows[0].id, "home.trending-for-you");
        assert_eq!(d.held_rows(), rows);
        let page = d.page(&rows[0].key(), 0, Some("token"));
        assert!(!page.faulted);
        let ids: Vec<(&str, &str)> = page.rows.iter().map(|p| (p.id.as_str(), p.type_.as_str())).collect();
        assert_eq!(ids, [("tt0000001", "movie"), ("tmdb:42", "series")]);
        assert!(d.page(&rows[0].key(), 20, Some("token")).rows.is_empty(), "a Discover row is one page");

        let port: u16 = {
            let server = serve(vec![("/library/all?type=1&guid=plex%3A%2F%2Fmovie%2Faaa",
                json!({"MediaContainer": {"Metadata": [{"type": "movie", "ratingKey": "77", "guid": "plex://movie/aaa", "title": "Film A"}]}}))]);
            server.rsplit(':').next().unwrap().parse().unwrap()
        };
        let record = json!({"clientIdentifier": "office-mac", "accessToken": "server-token",
            "connections": [{"address": "127.0.0.1", "port": port, "uri": "https://127-0-0-1.x.plex.direct:1", "local": true}]});
        let copies = d.copies(&[("movie".into(), "plex://movie/aaa".into()), ("series".into(), "plex://show/bbb".into())], &[record]);
        assert_eq!(copies.len(), 1, "only the film is on the server");
        let copy = &copies["plex://movie/aaa"];
        assert_eq!((copy["ratingKey"].as_str(), copy[COPY_SERVER].as_str()), (Some("77"), Some("office-mac")));
        assert_eq!(d.copies(&[("movie".into(), "plex://movie/aaa".into())], &[]).len(), 1, "the answer is reused");
    }

    /// No base or no token: no rows and nothing asked.
    #[test]
    fn without_a_base_or_a_token_there_are_no_rows() {
        assert!(Discover::new(None).rows(Some("t")).is_empty());
        assert!(Discover::new(Some("http://127.0.0.1:9".into())).rows(None).is_empty());
        assert!(Discover::new(None).page("plex-discover/row/x", 0, None).faulted);
        assert!(Discover::new(None).copies(&[("movie".into(), "plex://movie/a".into())], &[]).is_empty());
    }
}
