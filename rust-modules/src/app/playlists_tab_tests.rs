//! Plyńuvio: the Playlists tab through the real loop (`World`, the app tier's one rig): the strip
//! opens it, it arrives on its first card, OK opens that playlist's page, BACK returns to the tab,
//! and the tab's strip and BACK reach Home.

use super::*;
use super::test_support::World;
use plx_plex::plex::collections::Listing;

/// OK on a card opens that playlist's page; BACK from there returns to the tab.
#[test]
fn a_card_on_the_playlists_tab_opens_its_playlist_and_back_returns() {
    let mut w = World::playlists("playlists-open", 4);
    assert!(w.focus().is_some_and(|key| key.elem < plx_ui::dispatch::STRIP_BASE), "the tab arrives on a card");
    w.press(Key::Ok);
    w.frames(20);
    match w.d.top_arg() {
        Some(AppArg::Content(ContentArg::Collection(id))) => {
            assert_eq!((id.listing, id.rk.as_str(), id.name.as_str()), (Listing::Playlist, "p0", "Playlist 0"));
        }
        other => panic!("OK on a playlist card opened {:?}", other.map(|a| a.route_word())),
    }
    w.press(Key::Back);
    w.frames(30);
    assert!(w.on(&AppArg::Playlists), "BACK from a playlist returns to the tab");
}

/// BACK from the top of the tab goes Home, as every other tab's does.
#[test]
fn back_from_the_playlists_tab_goes_home() {
    let mut w = World::playlists("playlists-back", 4);
    w.press(Key::Back);
    w.frames(40);
    assert!(w.on(&AppArg::Home), "BACK from the Playlists tab leaves for Home, not {:?}", w.d.top_arg().map(|a| a.route_word()));
}

/// The strip over the tab: Up from the first row reaches the bar on the tab's own mark, and a
/// press on another pill goes there (the tab routes its strip through Home's requests).
#[test]
fn the_strip_over_the_playlists_tab_goes_to_the_other_tabs() {
    let mut w = World::playlists("playlists-strip", 4);
    w.press(Key::Up);
    assert_eq!(w.elem(), Some(plx_ui::widgets::TAB_KEY_PLAYLISTS), "Up from the grid seats the tab's own mark");
    w.press(Key::Left);
    assert_eq!(w.elem(), Some(plx_ui::widgets::TAB_KEY_WATCHLIST), "the Watchlist mark is just before it");
    w.press(Key::Ok);
    w.frames(60);
    assert!(w.on(&AppArg::Watchlist), "the strip opens the Watchlist from the Playlists tab");
}
