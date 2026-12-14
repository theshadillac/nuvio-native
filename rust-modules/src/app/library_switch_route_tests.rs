//! **R15, the Library switch**, key-driven on a real `Dispatcher<AppHost>` over a real store: what
//! the header names after a library switch settles. (Plyńuvio: the header's one library control
//! names the library on view; the switch is picked from the Libraries menu it opens.)

use super::test_support::{World, FILM_CLUB};

/// The section the STORE holds as current: the truth the page's published snapshot follows a frame
/// later.
fn store_current(r: &World) -> Option<usize> {
    let mut snapshot = plx_data::stores::browse::DirectorySnapshot::default();
    r.bridge.stores().browse.borrow().observe_pin_write();
    let mut keys = plx_plex::plex::ClientKeys::default();
    crate::app::adapters::stores::refill_client_keys(&mut keys);
    let input = plx_data::browse::BrowseRosterInput { /* Fork Nuvio: addon_gen None here; only the Bridge capture carries the real generation (see browse/mod.rs). */ addon_gen: None, tenure: 0,
        keys: &keys, session: &plx_plex::plex::session::peek(),
        visible_generation: plx_plex::plex::session::visible_generation(),
        settled: plx_plex::plex::session::peek_settled().is_some(),
        profile_key: &plx_plex::plex::session::current_profile_key(),
        seat: &plx_plex::plex::session::current_seat(),
        live_tv_channels: 0,
        live_tv_source: None,
    };
    r.bridge.stores().browse.borrow_mut().capture_directory(&mut snapshot, &input);
    snapshot.view().current()
}

/// The library the header's control names: the one library on its row.
fn named(r: &World) -> Option<usize> {
    let libraries = r.library().probe_libraries();
    assert!(libraries.len() <= 1, "the header names one library, the one on view: {libraries:?}");
    libraries.first().map(|(_, section)| *section)
}

/// **The library control keeps naming the library that was switched to** once the switch settles.
///
/// The page reads which library is "on view" from its own `pending` target while the grid fades out
/// and from the directory's current library afterwards (`view_section`). `flush` consumes `pending`
/// in the frame the store is told to switch, and the page's published snapshot follows the store a
/// frame later, so there is a window in which `pending` is gone and the snapshot still names the OLD
/// library. A fixture with no store never leaves that window (its directory never changes), so the
/// header went back to the old library from the fifth frame on (lane F2). With the real store the
/// directory follows: this pins that it does, on EVERY frame, the window included.
#[test]
fn the_header_keeps_naming_the_library_that_was_switched_to_once_the_switch_settles() {
    let mut r = World::movies_library("route-plate-after-switch", true);
    assert_eq!(named(&r), Some(0), "premise: the control starts on Movies");
    let control = r.library().probe_libraries()[0].0;

    // Focus on the control is not a switch.
    r.walk_header_to(control);
    assert_eq!(named(&r), Some(0), "focus alone never switches the library");
    assert_eq!(store_current(&r), Some(0));

    // The menu's pick switches; watch every frame until the store has followed and a while after.
    r.pick_library(FILM_CLUB);
    let mut landed_at = None;
    for frame in 0..90 {
        let (name, store, published) = (named(&r), store_current(&r), r.bridge.retained().directory.view().current());
        if landed_at.is_none() && name == Some(FILM_CLUB) { landed_at = Some(frame); }
        if landed_at.is_some() {
            assert_eq!(name, Some(FILM_CLUB), "frame {frame}: the header went back to {name:?} after naming Film Club (store {store:?}, published {published:?})");
        }
        r.step(vec![]);
    }
    assert!(landed_at.is_some(), "the pick switched the library the header names");
    assert_eq!(store_current(&r), Some(FILM_CLUB), "premise: the switch settled, `flush` consumed `pending` and the store followed");
    assert_eq!(r.bridge.retained().directory.view().current(), Some(FILM_CLUB), "the page's snapshot followed the store");
    assert_eq!(named(&r), Some(FILM_CLUB), "the control rests on the library that was switched to");
}
