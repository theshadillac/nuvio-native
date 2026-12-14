//! Plyńuvio: **is a film out for home viewing yet?** A film still in theaters is listed by the
//! catalogs (TMDB Popular, Plex Discover's Most Watchlisted…) but has nothing Nuvio can stream: the
//! account's stream filters drop camera copies and early leaks, so its stream list is empty until a
//! real digital release exists (stack doc 35). The cards say so instead of leaving it to be found
//! after a press: a film that is not out carries [`FIELD`] (`theaters`, or `coming` with its date),
//! and the app marks its poster, words its caption and its page, and says why the stream list is
//! empty.
//!
//! **Where the answer comes from.** TMDB's release dates for the film, every country's, each with
//! its type ([`release_of`]): a digital, physical or TV release on or before today means out; a
//! theatrical release in the last [`THEATRICAL_WINDOW_DAYS`] with none of those means in theaters; a
//! first date still ahead means coming. TMDB lists no home release for many old films, so a
//! theatrical release older than the window counts as out, and a film TMDB knows no dates for is
//! never marked.
//!
//! **What it costs.** Films only, never a series. ONE worker thread asks TMDB (an IMDb id is first
//! mapped to TMDB's through the permanent `shim_tmdb_ids` table), one request per film, and the
//! answer is kept in memory and in the store's TMDB cache: a film that is out for
//! [`FRESH_OUT`], one that is not for [`FRESH_NOT_OUT`] (it changes when the digital release
//! lands). A card never waits on it: until the answer is in, the card is simply not marked, and the
//! worker moves the content generation so Home repaints once marks have arrived. No stream source
//! is ever asked.

use plx_nuvio_store::NuvioCache;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// The row field a film that is not out carries: `theaters`, `coming YYYY-MM-DD` or `coming`.
pub const FIELD: &str = "plynuvioRelease";
/// How long after its first theatrical date a film with no home release still counts as in
/// theaters. Films reach digital release well inside it today; past it, TMDB more likely just
/// lacks the date (an old film), and the film is taken as out.
const THEATRICAL_WINDOW_DAYS: i64 = 120;
/// How long a festival premiere with nothing after it still reads as coming.
const PREMIERE_WINDOW_DAYS: i64 = 365;
/// How long an "out" answer is kept.
const FRESH_OUT: Duration = Duration::from_secs(30 * 24 * 3600);
/// How long a "not out" answer is kept (the digital release can land any day).
const FRESH_NOT_OUT: Duration = Duration::from_secs(12 * 3600);
/// Films queued at most; a dropped one is asked again by a later paint.
#[cfg(not(test))]
const QUEUE_DEPTH: usize = 512;
/// Marks found per content-generation move while a batch is filled.
const BUMP_EVERY: usize = 12;
/// How long the worker idles before treating a batch as finished.
const IDLE: Duration = Duration::from_secs(3);

/// Whether a film is out for home viewing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Release {
    /// Out on digital, disc or TV, or nothing says otherwise.
    Home,
    /// Released in theaters recently, with no home release yet.
    Theaters,
    /// Not released yet; the first date it opens on, when TMDB knows it (`YYYY-MM-DD`).
    Coming(Option<String>),
}

impl Release {
    /// The row field's value, `None` for a film that is out.
    pub fn marker(&self) -> Option<String> {
        match self {
            Release::Home => None,
            Release::Theaters => Some("theaters".to_owned()),
            Release::Coming(Some(date)) => Some(format!("coming {date}")),
            Release::Coming(None) => Some("coming".to_owned()),
        }
    }

    fn to_json(&self) -> Value {
        match self {
            Release::Home => json!({"s": "home"}),
            Release::Theaters => json!({"s": "theaters"}),
            Release::Coming(date) => json!({"s": "coming", "d": date}),
        }
    }

    fn of_json(value: &Value) -> Option<Release> {
        match value["s"].as_str()? {
            "home" => Some(Release::Home),
            "theaters" => Some(Release::Theaters),
            "coming" => Some(Release::Coming(value["d"].as_str().map(str::to_owned))),
            _ => None,
        }
    }

    fn fresh_for(&self) -> Duration {
        if *self == Release::Home { FRESH_OUT } else { FRESH_NOT_OUT }
    }
}

/// Days since 1970-01-01 of a `YYYY-MM-DD` date (anything after the day is ignored).
pub fn days_of(date: &str) -> Option<i64> {
    let day = date.get(..10)?;
    let mut parts = day.split('-');
    let (y, m, d): (i64, i64, i64) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) { return None; }
    // Howard Hinnant's days_from_civil.
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// The `YYYY-MM-DD` date of a day count since 1970-01-01.
pub fn date_of(days: i64) -> String {
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Today, as days since 1970-01-01 (UTC).
pub fn today() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64 / 86_400)
}

/// **A film's release state from TMDB's `release_dates` answer**, on day `today` (see the module
/// doc for the rule).
pub fn release_of(answer: &Value, today: i64) -> Release {
    let mut home = false;
    let mut theatrical: Option<i64> = None;
    let mut premiere: Option<i64> = None;
    let mut ahead: Option<i64> = None;
    for country in answer["results"].as_array().into_iter().flatten() {
        for date in country["release_dates"].as_array().into_iter().flatten() {
            let Some(day) = date["release_date"].as_str().and_then(days_of) else { continue };
            let kind = date["type"].as_i64().unwrap_or(0);
            match kind {
                4..=6 if day <= today => home = true,
                2 | 3 => theatrical = Some(theatrical.map_or(day, |t: i64| t.min(day))),
                1 => premiere = Some(premiere.map_or(day, |p: i64| p.min(day))),
                _ => {}
            }
            if day > today && (1..=6).contains(&kind) {
                ahead = Some(ahead.map_or(day, |a: i64| a.min(day)));
            }
        }
    }
    if home {
        return Release::Home;
    }
    match (theatrical, premiere) {
        (Some(first), _) if first <= today => {
            if today - first <= THEATRICAL_WINDOW_DAYS { Release::Theaters } else { Release::Home }
        }
        (Some(first), _) => Release::Coming(Some(date_of(first))),
        (None, Some(first)) if first > today => Release::Coming(Some(date_of(first))),
        (None, Some(first)) if today - first <= PREMIERE_WINDOW_DAYS => Release::Coming(ahead.map(date_of)),
        _ => match ahead {
            Some(day) if theatrical.is_none() && premiere.is_none() => Release::Coming(Some(date_of(day))),
            _ => Release::Home,
        },
    }
}

/// The store key of one film's answer (in the TMDB cache).
fn store_key(id: &str) -> String {
    format!("plynuvio-release:{id}")
}

/// This shim's release answers and the one worker that fills them.
pub(crate) struct ReleaseFill {
    tx: Mutex<Option<mpsc::SyncSender<String>>>,
    seen: Mutex<HashSet<String>>,
    known: Arc<Mutex<HashMap<String, (Release, Instant)>>>,
    store: Option<Arc<plx_nuvio_store::Store>>,
}

impl ReleaseFill {
    /// Spawn this shim's worker. `content_gen` moves when marks arrive, so Home repaints.
    #[cfg(not(test))]
    pub(crate) fn spawn(
        store: Option<Arc<plx_nuvio_store::Store>>,
        content_gen: Arc<AtomicU64>,
        workers: Option<Arc<crate::shim_store::WorkerCount>>,
    ) -> Arc<Self> {
        let (tx, rx) = mpsc::sync_channel::<String>(QUEUE_DEPTH);
        let known = Arc::new(Mutex::new(HashMap::new()));
        let guard = workers.map(|count| crate::shim_store::WorkerGuard::new(&count));
        let (worker_known, worker_store) = (Arc::clone(&known), store.clone());
        let _ = std::thread::Builder::new().name("pmsshim-release".into()).spawn(move || {
            let _guard = guard;
            run(rx, &worker_known, worker_store.as_ref(), &content_gen, |id| ask(id, worker_store.as_ref()));
        });
        Arc::new(ReleaseFill { tx: Mutex::new(Some(tx)), seen: Mutex::default(), known, store })
    }

    /// A handle with no worker: nothing is ever asked (host tests, synthetic boots). Answers the
    /// store already holds are still read.
    pub(crate) fn disabled(store: Option<Arc<plx_nuvio_store::Store>>) -> Arc<Self> {
        Arc::new(ReleaseFill { tx: Mutex::new(None), seen: Mutex::default(), known: Arc::default(), store })
    }

    /// Drop the queue: the worker finishes what is queued and exits.
    pub(crate) fn close(&self) {
        let _ = self.tx.lock().unwrap_or_else(|e| e.into_inner()).take();
    }

    /// **The row field for film `id`**, `None` while it is out or not known yet. Never waits: an
    /// unknown or stale film is queued for the worker, at most once per shim until it answers.
    pub(crate) fn marker(&self, id: &str) -> Option<String> {
        {
            let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
            match known.get(id) {
                Some((release, at)) if at.elapsed() < release.fresh_for() => return release.marker(),
                Some(_) => { known.remove(id); self.seen.lock().unwrap_or_else(|e| e.into_inner()).remove(id); }
                None => {}
            }
        }
        if let Some(release) = self.stored(id) {
            let marker = release.marker();
            self.known.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_owned(), (release, Instant::now()));
            return marker;
        }
        self.want(id);
        None
    }

    /// TEST ONLY: hold `release` as film `id`'s answer, as the worker would.
    #[cfg(test)]
    pub(crate) fn hold_for_test(&self, id: &str, release: Release) {
        self.known.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_owned(), (release, Instant::now()));
    }

    fn stored(&self, id: &str) -> Option<Release> {
        let bytes = self.store.as_deref()?.cache_get(NuvioCache::Enrich, &store_key(id))?;
        Release::of_json(&serde_json::from_slice(&bytes).ok()?)
    }

    fn want(&self, id: &str) {
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        if !seen.insert(id.to_owned()) { return; }
        let tx = self.tx.lock().unwrap_or_else(|e| e.into_inner());
        match tx.as_ref() {
            Some(tx) if tx.try_send(id.to_owned()).is_ok() => {}
            _ => { seen.remove(id); }
        }
    }
}

/// The worker: answer queued films one at a time (`ask`), and move the content generation when
/// marks have landed (every [`BUMP_EVERY`], and when a batch goes idle). Returns when the queue's
/// sender is gone.
fn run(rx: mpsc::Receiver<String>, known: &Mutex<HashMap<String, (Release, Instant)>>,
       store: Option<&Arc<plx_nuvio_store::Store>>, content_gen: &AtomicU64, ask: impl Fn(&str) -> Option<Release>) {
    let mut marked = 0usize;
    loop {
        let id = match rx.recv_timeout(IDLE) {
            Ok(id) => id,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if marked > 0 { content_gen.fetch_add(1, Ordering::Relaxed); marked = 0; }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if marked > 0 { content_gen.fetch_add(1, Ordering::Relaxed); }
                return;
            }
        };
        let Some(release) = ask(&id) else { continue };
        if let Some(store) = store {
            if let Ok(bytes) = serde_json::to_vec(&release.to_json()) {
                let _ = store.cache_put(NuvioCache::Enrich, &store_key(&id), release.fresh_for(), &bytes);
            }
        }
        let shows = release != Release::Home;
        known.lock().unwrap_or_else(|e| e.into_inner()).insert(id, (release, Instant::now()));
        if shows {
            marked += 1;
            if marked >= BUMP_EVERY { content_gen.fetch_add(1, Ordering::Relaxed); marked = 0; }
        }
    }
}

/// One film's answer from TMDB, `None` when TMDB has no key here, does not know the film or does
/// not answer (asked again at the next launch).
#[cfg(not(test))]
fn ask(id: &str, store: Option<&Arc<plx_nuvio_store::Store>>) -> Option<Release> {
    use crate::shim_pms::TmdbIdLookup;
    let client = plx_stremio::addons_tmdb::TmdbClient::from_env()?;
    let tmdb = crate::shim_tmdb_ids::PersistentIdLookup::new(&client, store.cloned()).movie_id(id).ok()??;
    let answer = client.movie_release_dates(tmdb).ok()?;
    Some(release_of(&answer, today()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dates(rows: &[(&str, i64, &str)]) -> Value {
        let mut by: std::collections::BTreeMap<&str, Vec<Value>> = Default::default();
        for (country, kind, date) in rows {
            by.entry(country).or_default().push(json!({"type": kind, "release_date": format!("{date}T00:00:00.000Z")}));
        }
        json!({"results": by.into_iter().map(|(c, d)| json!({"iso_3166_1": c, "release_dates": d})).collect::<Vec<_>>()})
    }

    #[test]
    fn day_counts_round_trip_through_the_calendar() {
        assert_eq!(days_of("1970-01-01"), Some(0));
        assert_eq!(days_of("2026-12-13T00:00:00.000Z"), Some(20_800));
        assert_eq!(date_of(20_800), "2026-12-13");
        assert_eq!(date_of(11_016), "2000-02-29");
        for day in [-1000, 0, 59, 60, 11_016, 20_800, 30_000] {
            assert_eq!(days_of(&date_of(day)), Some(day));
        }
        assert_eq!(days_of("2026-13-01"), None);
        assert_eq!(days_of("soon"), None);
    }

    /// In theaters: a theatrical release a month ago and no home release anywhere; out once any
    /// country has a digital release on or before today.
    #[test]
    fn a_film_in_theaters_is_out_once_any_country_releases_it_for_home() {
        let today = days_of("2026-12-13").unwrap();
        let in_theaters = dates(&[("US", 3, "2026-11-20"), ("GB", 3, "2026-11-21"), ("US", 4, "2027-01-09")]);
        assert_eq!(release_of(&in_theaters, today), Release::Theaters);
        assert_eq!(Release::Theaters.marker().as_deref(), Some("theaters"));
        let out = dates(&[("US", 3, "2026-10-01"), ("DE", 4, "2026-12-01")]);
        assert_eq!(release_of(&out, today), Release::Home);
        assert_eq!(Release::Home.marker(), None);
    }

    /// Coming: a first theatrical date still ahead, with its date; a streaming original whose only
    /// date is a digital one ahead; out on the day it lands.
    #[test]
    fn a_film_not_released_yet_is_coming_with_its_first_date() {
        let today = days_of("2026-12-13").unwrap();
        let ahead = dates(&[("US", 3, "2027-02-14"), ("FR", 3, "2027-02-11")]);
        assert_eq!(release_of(&ahead, today), Release::Coming(Some("2027-02-11".into())));
        assert_eq!(release_of(&ahead, today).marker().as_deref(), Some("coming 2027-02-11"));
        let original = dates(&[("US", 4, "2026-12-20")]);
        assert_eq!(release_of(&original, today), Release::Coming(Some("2026-12-20".into())));
        assert_eq!(release_of(&original, days_of("2026-12-20").unwrap()), Release::Home);
    }

    /// An old film TMDB lists only theatrical dates for is out; a film with no dates is never
    /// marked; a festival premiere this year with nothing after it is coming, a stale one is out.
    #[test]
    fn missing_dates_never_mark_a_film_that_is_long_out() {
        let today = days_of("2026-12-13").unwrap();
        assert_eq!(release_of(&dates(&[("US", 3, "1999-03-31")]), today), Release::Home);
        assert_eq!(release_of(&json!({"results": []}), today), Release::Home);
        assert_eq!(release_of(&json!({}), today), Release::Home);
        assert_eq!(release_of(&dates(&[("FR", 1, "2026-05-20")]), today), Release::Coming(None));
        assert_eq!(release_of(&dates(&[("FR", 1, "2024-05-20")]), today), Release::Home);
        assert_eq!(release_of(&dates(&[("US", 3, "2026-08-20")]), today), Release::Theaters, "inside the window");
        assert_eq!(release_of(&dates(&[("US", 3, "2026-08-01")]), today), Release::Home, "past the window");
    }

    #[test]
    fn an_answer_survives_the_store_shape() {
        for release in [Release::Home, Release::Theaters, Release::Coming(None), Release::Coming(Some("2027-01-09".into()))] {
            assert_eq!(Release::of_json(&release.to_json()), Some(release));
        }
        assert_eq!(Release::of_json(&json!({"s": "x"})), None);
    }

    /// The worker answers each queued film, keeps the answer, and moves the content generation once
    /// marks have landed (an "out" answer moves nothing).
    #[test]
    fn the_worker_keeps_each_answer_and_tells_home_once_marks_land() {
        let (tx, rx) = mpsc::sync_channel::<String>(8);
        let known = Mutex::new(HashMap::new());
        let gen = AtomicU64::new(0);
        for id in ["tt1", "tt2", "tt3"] { tx.send(id.into()).unwrap(); }
        drop(tx);
        run(rx, &known, None, &gen, |id| match id {
            "tt1" => Some(Release::Theaters),
            "tt2" => Some(Release::Home),
            _ => None,
        });
        let known = known.into_inner().unwrap();
        assert_eq!(known.get("tt1").map(|(r, _)| r.clone()), Some(Release::Theaters));
        assert_eq!(known.get("tt2").map(|(r, _)| r.clone()), Some(Release::Home));
        assert!(!known.contains_key("tt3"), "a film TMDB did not answer for is asked again later");
        assert_eq!(gen.load(Ordering::Relaxed), 1, "one mark landed: Home repaints once");
    }

    /// A disabled fill (tests, synthetic boots) asks nothing and marks nothing it has not stored.
    #[test]
    fn a_disabled_fill_marks_nothing_it_does_not_hold() {
        let fill = ReleaseFill::disabled(None);
        assert_eq!(fill.marker("tt0000001"), None);
        fill.known.lock().unwrap().insert("tt0000002".into(), (Release::Theaters, Instant::now()));
        assert_eq!(fill.marker("tt0000002").as_deref(), Some("theaters"));
    }
}
