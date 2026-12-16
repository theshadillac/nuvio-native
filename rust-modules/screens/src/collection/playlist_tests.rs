//! Plyńuvio: the collection page as a playlist's page (Play, Shuffle, OK plays the playlist from an
//! item) and as the Playlists tab (a strip page whose cards open their playlist).
use super::tests::{cx, step, CollectionHost};
use super::*;
use plx_ui::fixture::FixtureMeasure;
use plx_machine::machine::{FocusKey, PressId, Stamped};

const ENTRY: EntryId = EntryId(9);

fn film(rk: &str) -> PmsMovie {
    PmsMovie { rk: rk.into(), title: rk.into(), part: format!("/library/parts/{rk}/file.mkv"), resume_ms: 60_000,
        dur_ns: 7_200_000_000_000, ..Default::default() }
}

fn playlist_card(rk: &str, title: &str) -> PmsMovie {
    PmsMovie { rk: rk.into(), title: title.into(), kind: plx_data::pms::KIND_COLLECTION, playlist: true,
        child_count: 4, ..Default::default() }
}

/// A page over `id`, its store holding `items`, synced and ticked once.
fn opened(id: CollectionRef, items: Vec<PmsMovie>) -> (plx_data::stores::collection::CollectionStore, CollectionScreen) {
    let mut store = plx_data::stores::collection::CollectionStore::default();
    store.run(CollectionCmd::Open { target: CollectionTarget { id: id.clone(), want: PAGE_SIZE } }, &plx_plex::plex::ClientKeys::default());
    let status = if items.is_empty() { CollectionStatus::Empty } else { CollectionStatus::Ready };
    store.install_for_test(items, status);
    let mut screen = CollectionScreen::new(ENTRY, id);
    screen.page.sync(store.view().current().unwrap(), &FixtureMeasure);
    step(&mut screen, ScreenEvent::Tick(Tick { ms: 16, dt_us: 16_667 }), &cx(store.view(), None));
    (store, screen)
}

fn rainy_day() -> CollectionRef { CollectionRef::playlist(plx_plex::plex::ServerId::UNSET, "77", "Rainy day") }

fn tab() -> CollectionRef { CollectionRef::playlists(plx_plex::plex::ServerId::UNSET, "Playlists") }

/// The playlist plays the outs ask for: `(item, playlist, shuffle, resume_ns)`.
fn plays(out: &[Stamped<CollectionHost>]) -> Vec<(String, String, bool, i64)> {
    out.iter().filter_map(|e| match &e.fx {
        Fx::App(AppFx::Content(ContentReq::Play { play: PlayIntent::Playlist { item, playlist, shuffle }, resume_ns })) =>
            Some((item.rk.clone(), playlist.clone(), *shuffle, *resume_ns)),
        _ => None,
    }).collect()
}

/// OK on an item of a playlist plays the playlist from it, at the item's own resume point; it
/// does not open the item's page (the hold menu still does).
#[test]
fn ok_on_a_playlists_item_plays_the_playlist_from_it() {
    let (store, mut screen) = opened(rainy_day(), vec![film("a"), film("b"), film("c")]);
    let key = screen.key_at(store.view().current().unwrap(), 1);
    let out = step(&mut screen, ScreenEvent::PressCommit(PressId(1)), &cx(store.view(), Some(key)));
    let resume = plx_data::metadata::resume_ns(60_000, 7_200_000);
    assert!(resume > 0);
    assert_eq!(plays(&out), vec![("b".to_owned(), "77".to_owned(), false, resume)]);
    assert!(!out.iter().any(|e| matches!(&e.fx, Fx::App(AppFx::Content(ContentReq::Push(_))))));
}

/// Play starts the playlist at its first item, from its start; Shuffle starts it at one of the
/// items held and asks the server to shuffle the rest.
#[test]
fn play_starts_at_the_first_item_and_shuffle_at_a_held_one_shuffled() {
    let (store, mut screen) = opened(rainy_day(), vec![film("a"), film("b"), film("c")]);
    let out = step(&mut screen, ScreenEvent::Activate(PLAY_ELEM), &cx(store.view(), None));
    assert_eq!(plays(&out), vec![("a".to_owned(), "77".to_owned(), false, 0)]);
    for ms in [0, 16, 1_000, 99_999] {
        let cx = Cx { tick: Tick { ms, dt_us: 16_667 }, ..cx(store.view(), None) };
        let out = step(&mut screen, ScreenEvent::Activate(SHUFFLE_ELEM), &cx);
        let played = plays(&out);
        assert_eq!(played.len(), 1);
        let (rk, playlist, shuffle, resume) = &played[0];
        assert!(["a", "b", "c"].contains(&rk.as_str()) && playlist == "77" && *shuffle && *resume == 0, "{played:?}");
    }
}

/// The head of a playlist is Play then Shuffle, Left and Right between them, Down to the items;
/// a playlist with nothing in it offers neither.
#[test]
fn a_playlists_head_is_play_and_shuffle_and_an_empty_one_offers_none() {
    let (store, screen) = opened(rainy_day(), vec![film("a"), film("b")]);
    let page = &screen.page;
    assert_eq!(StackPage::<CollectionHost>::plain_len(page, Sec::Head), 2);
    assert_eq!(StackPage::<CollectionHost>::plain_elem(page, Sec::Head, 0), Some(PLAY_ELEM));
    assert_eq!(StackPage::<CollectionHost>::plain_elem(page, Sec::Head, 1), Some(SHUFFLE_ELEM));
    assert_eq!(StackPage::<CollectionHost>::plain_step(page, Sec::Head, 0, Dir::Right), Some(1));
    assert_eq!(StackPage::<CollectionHost>::plain_step(page, Sec::Head, 1, Dir::Right), None);
    assert_eq!(StackPage::<CollectionHost>::plain_step(page, Sec::Head, 1, Dir::Left), Some(0));
    assert!(page.links_c.contains(&Link { from: HEADER_GROUP, dir: Dir::Down, to: GRID_GROUP }));
    let mut sections = Vec::new();
    StackPage::<CollectionHost>::sections(page, &cx(store.view(), None), &mut sections);
    assert!(matches!(sections[0].kind, Kind::Custom { focusable: true, .. }));
    // the two pills stand on the art's foot, in the text column, side by side
    let [(_, _, _, play), (_, _, _, shuffle)] = playlist_buttons(&FixtureMeasure);
    assert_eq!((play.x, play.y + play.h), (COL_X, HEADER_TOP + ART_H));
    assert!(shuffle.x > play.x + play.w && shuffle.y == play.y);

    let (store, mut screen) = opened(rainy_day(), Vec::new());
    let mut sections = Vec::new();
    StackPage::<CollectionHost>::sections(&screen.page, &cx(store.view(), None), &mut sections);
    assert!(matches!(sections[0].kind, Kind::Custom { focusable: false, .. }));
    let out = step(&mut screen, ScreenEvent::Activate(PLAY_ELEM), &cx(store.view(), None));
    assert!(plays(&out).is_empty());
}

/// A playlist's meta line says it is one: "3 items · Playlist"; with nothing counted, "Playlist".
#[test]
fn a_playlists_meta_line_says_playlist() {
    let _en = plx_os::i18n::language_on_this_thread_for_test(plx_os::i18n::Preference::En);
    let (store, _) = opened(rainy_day(), vec![film("a"), film("b"), film("c")]);
    assert_eq!(meta_line(store.view().current().unwrap()).to_str().unwrap(), "3 items · Playlist");
    let (store, _) = opened(rainy_day(), Vec::new());
    assert_eq!(meta_line(store.view().current().unwrap()).to_str().unwrap(), "Playlist");
}

/// OK on a card of the Playlists tab opens that playlist's page, on the card's server; a card
/// there has no item menu.
#[test]
fn a_card_on_the_playlists_tab_opens_its_playlist() {
    let (store, mut screen) = opened(tab(), vec![playlist_card("77", "Rainy day"), playlist_card("78", "Heists")]);
    let key = screen.key_at(store.view().current().unwrap(), 1);
    let out = step(&mut screen, ScreenEvent::PressCommit(PressId(1)), &cx(store.view(), Some(key)));
    let pushed: Vec<CollectionRef> = out.iter().filter_map(|e| match &e.fx {
        Fx::App(AppFx::Content(ContentReq::Push(ContentArg::Collection(id)))) => Some(id.clone()),
        _ => None,
    }).collect();
    assert_eq!(pushed, vec![CollectionRef::playlist(plx_plex::plex::ServerId::UNSET, "78", "Heists")]);
    assert!(!StackPage::<CollectionHost>::card_has_menu(&screen.page, &cx(store.view(), Some(key)), Sec::Items, &key.elem));
    let out = step(&mut screen, ScreenEvent::PressHold(PressId(2)), &cx(store.view(), Some(key)));
    assert!(!out.iter().any(|e| matches!(&e.fx, Fx::App(AppFx::Content(ContentReq::ItemMenu)))));
}

/// The tab is a strip page: its pills are the Home page's requests, its own mark is where the
/// reader is, it names no page beneath it, and its column is the bar over the grid.
#[test]
fn the_playlists_tab_routes_the_strip_and_names_no_crumb() {
    use plx_ui::widgets::{TAB_KEY_CHIP, TAB_KEY_HOME, TAB_KEY_PLAYLISTS, TAB_KEY_SEARCH, TAB_KEY_WATCHLIST};
    assert_eq!(CollectionScreen::strip_press(TAB_KEY_HOME), Some(Some(HomeReq::Tab(HomeTab::Home))));
    assert_eq!(CollectionScreen::strip_press(TAB_KEY_SEARCH), Some(Some(HomeReq::Tab(HomeTab::Search))));
    assert_eq!(CollectionScreen::strip_press(TAB_KEY_WATCHLIST), Some(Some(HomeReq::Tab(HomeTab::Watchlist))));
    assert_eq!(CollectionScreen::strip_press(TAB_KEY_CHIP), Some(Some(HomeReq::Account)));
    assert_eq!(CollectionScreen::strip_press(TAB_KEY_PLAYLISTS), Some(None));
    assert_eq!(CollectionScreen::strip_press(FIRST_CARD_ELEM), None);

    let (store, mut screen) = opened(tab(), vec![playlist_card("77", "Rainy day")]);
    let key = FocusKey { entry: ENTRY, elem: TAB_KEY_SEARCH };
    let out = step(&mut screen, ScreenEvent::PressCommit(PressId(3)), &cx(store.view(), Some(key)));
    assert!(out.iter().any(|e| matches!(&e.fx, Fx::App(AppFx::Home(HomeReq::Tab(HomeTab::Search))))));
    assert!(Screen::<CollectionHost>::crumb(&screen, &cx(store.view(), None)).is_none());
    assert_eq!(Screen::<CollectionHost>::name(&screen), crate::registry::word::PLAYLISTS);
    let mut links = Vec::new();
    Screen::<CollectionHost>::links(&screen, &mut links);
    assert!(links.iter().any(|l| l.from == plx_ui::containers::tabs::STRIP && l.to == GRID_GROUP), "{links:?}");
    assert_eq!(Screen::<CollectionHost>::chrome_tuck(&screen), 0.0, "at rest the bar is shown");
}

/// BACK on the tab, from the top of its grid, leaves for Home; a collection's BACK is still the
/// content stack's.
#[test]
fn back_on_the_playlists_tab_leaves_for_home() {
    let (store, mut screen) = opened(tab(), vec![playlist_card("77", "Rainy day")]);
    let key = screen.key_at(store.view().current().unwrap(), 0);
    let back = || ScreenEvent::Input(InputEvent { at: Tick::default(), source: plx_machine::machine::Source::RemoteFifo,
        kind: InputKind::Key { key: Key::Back, edge: Edge::Down, sym: 0, wcode: 0, at_edge: false } });
    let out = step(&mut screen, back(), &cx(store.view(), Some(key)));
    assert!(out.iter().any(|e| matches!(&e.fx, Fx::App(AppFx::Home(HomeReq::Tab(HomeTab::Home))))), "BACK from the top leaves");
    let (store, mut screen) = opened(rainy_day(), vec![film("a")]);
    let out = step(&mut screen, back(), &cx(store.view(), None));
    assert!(out.iter().any(|e| matches!(&e.fx, Fx::App(AppFx::Content(ContentReq::Back)))));
}

/// The tab arrives on its first card once its listing lands; while the listing is on its way it
/// seats nothing and holds the arrow keys.
#[test]
fn the_playlists_tab_arrives_on_its_first_card_once_its_listing_lands() {
    let mut store = plx_data::stores::collection::CollectionStore::default();
    store.run(CollectionCmd::Open { target: CollectionTarget { id: tab(), want: PAGE_SIZE } }, &plx_plex::plex::ClientKeys::default());
    let mut screen = CollectionScreen::new(ENTRY, tab());
    let mint = ScreenEvent::Enter(Enter::Fresh { focus: FocusTarget::ContainerGroup(GRID_GROUP) });
    let out = step(&mut screen, mint, &cx(store.view(), None));
    assert!(out.iter().any(|e| matches!(&e.fx, Fx::App(AppFx::Store(..)))), "the arrival asks the store");
    assert!(!out.iter().any(|e| matches!(&e.fx, Fx::Deliver(_, Delivery::Screen(ScreenEvent::Enter(Enter::Fresh {
        focus: FocusTarget::FirstInGroupAnimated(_) }))))), "nothing to seat yet");
    assert!(Screen::<CollectionHost>::holds_arrival(&screen, Dir::Down));

    store.install_for_test(vec![playlist_card("77", "Rainy day"), playlist_card("78", "Heists")], CollectionStatus::Ready);
    let out = step(&mut screen, ScreenEvent::Tick(Tick { ms: 16, dt_us: 16_667 }), &cx(store.view(), None));
    assert!(out.iter().any(|e| matches!(&e.fx, Fx::Deliver(_, Delivery::Screen(ScreenEvent::Enter(Enter::Fresh {
        focus: FocusTarget::FirstInGroupAnimated(GRID_GROUP) }))))), "the first card takes the arrival");
    assert!(!Screen::<CollectionHost>::holds_arrival(&screen, Dir::Down));
}

/// The tab's quiet answers name playlists: none made yet, or no own server to read them from.
#[test]
fn the_playlists_tabs_quiet_answers_name_playlists() {
    let _en = plx_os::i18n::language_on_this_thread_for_test(plx_os::i18n::Preference::En);
    let (store, _) = opened(tab(), Vec::new());
    let overlay = CollectionScreen::status_overlay(store.view().current(), Mode::Tab, 0, &FixtureMeasure);
    assert_eq!(overlay.caption.to_str().unwrap(), plx_os::i18n::msg::browse_playlists_empty());
    let mut store = plx_data::stores::collection::CollectionStore::default();
    store.run(CollectionCmd::Open { target: CollectionTarget { id: tab(), want: PAGE_SIZE } }, &plx_plex::plex::ClientKeys::default());
    store.install_for_test(Vec::new(), CollectionStatus::Unavailable);
    let overlay = CollectionScreen::status_overlay(store.view().current(), Mode::Tab, 0, &FixtureMeasure);
    assert_eq!(overlay.caption.to_str().unwrap(), plx_os::i18n::msg::browse_playlists_no_server());
}

/// A playlist's summary that does not fit its two lines is a stop above Play, as a collection's
/// is: Up from Play reaches it, OK there opens the sheet that holds it whole, Down returns to Play.
#[test]
fn a_playlists_long_summary_is_a_stop_above_play_that_opens_it_whole() {
    let (mut store, mut screen) = opened(rainy_day(), vec![film("a"), film("b")]);
    let long = "A long rainy afternoon of films chosen for the sound of rain against the window. ".repeat(12);
    store.edit_for_test(|c| c.summary = long);
    screen.page.sync(store.view().current().unwrap(), &FixtureMeasure);
    let page = &screen.page;
    assert_eq!(StackPage::<CollectionHost>::plain_len(page, Sec::Head), 3);
    let elem = |n| StackPage::<CollectionHost>::plain_elem(page, Sec::Head, n);
    assert_eq!([elem(0), elem(1), elem(2)], [Some(HEADER_ELEM), Some(PLAY_ELEM), Some(SHUFFLE_ELEM)]);
    assert_eq!(StackPage::<CollectionHost>::plain_name(page, Sec::Head, 0), Some("summary"));
    assert_eq!(StackPage::<CollectionHost>::plain_step(page, Sec::Head, 1, Dir::Up), Some(0), "Up from Play");
    assert_eq!(StackPage::<CollectionHost>::plain_step(page, Sec::Head, 2, Dir::Up), Some(0), "Up from Shuffle");
    assert_eq!(StackPage::<CollectionHost>::plain_step(page, Sec::Head, 0, Dir::Down), Some(1), "Down to Play");
    assert_eq!(StackPage::<CollectionHost>::plain_step(page, Sec::Head, 1, Dir::Right), Some(2));
    let out = step(&mut screen, ScreenEvent::Activate(HEADER_ELEM), &cx(store.view(), None));
    assert!(out.iter().any(|e| matches!(&e.fx, Fx::App(AppFx::Content(ContentReq::Panel(ContentPanel::CollectionAbout))))));
}

/// Every card on the Playlists tab carries its playlist's name under it (the grid's one-line mode);
/// a collection's and a playlist's own items keep their usual captions.
#[test]
fn every_card_on_the_playlists_tab_is_named_under_it() {
    let (store, screen) = opened(tab(), vec![playlist_card("77", "Rainy day"), playlist_card("78", "Heists")]);
    assert!(Mode::Tab.grid_spec().value_line && !Mode::Playlist.grid_spec().value_line);
    let cx = cx(store.view(), None);
    let members = StackPage::<CollectionHost>::cards(&screen.page, &cx, Sec::Items).expect("the tab has cards");
    let names: Vec<Option<String>> = (0..2).map(|i| CardSource::<CollectionHost>::label(&members, i).value.map(|v| v.text)).collect();
    assert_eq!(names, vec![Some("Rainy day".to_owned()), Some("Heists".to_owned())]);

    let (store, screen) = opened(rainy_day(), vec![film("a")]);
    let cx = super::tests::cx(store.view(), None);
    let members = StackPage::<CollectionHost>::cards(&screen.page, &cx, Sec::Items).unwrap();
    assert!(CardSource::<CollectionHost>::label(&members, 0).value.is_none());
}
