//! Plyńuvio: the profile menu's *Exit* row (`LoopReq::ExitApp`) reaches the run loop.
use super::*;
use plx_plex::plex::session::Session;

/// The request completes, and the run loop is told once to stop (`run`'s `take_exit_request`):
/// it then ends exactly as the remote's EXIT key ends it.
#[test]
fn the_exit_row_asks_the_run_loop_to_stop_once() {
    let _serial = plx_base::testlock::serial();
    let (runtime, retained) = crate::app::bridge::BridgeRetained::for_session_test(
        plx_session::auth::SessionInit::captured(Session { client_id: "synthetic-exit-row".into(), ..Default::default() }));
    let mut harness = crate::app::runtime_owners::Harness::from_parts(runtime, retained);
    let mut bridge = harness.bridge();
    let mut pages = Dispatcher::<AppHost>::new();
    pages.emit(MachineId::Nav, Fx::App(AppFx::Loop(LoopReq::ExitApp)));
    let mut owned = super::test_support::TestCommandResources::new();
    let mut resources = owned.borrow();
    assert!(!bridge.retained.take_exit_request(), "rig: nothing asked yet");
    super::frame_with_commands(&mut pages, &mut bridge, &mut resources, Tick::default(), vec![], &mut plx_ui::dispatch::NoTap);
    assert_eq!(bridge.retained.screen_command_receipts[0].2, plx_machine::machine::AppCommandOutcome::Completed);
    assert!(bridge.retained.take_exit_request(), "the Exit row asked the loop to stop");
    assert!(!bridge.retained.take_exit_request(), "and it is answered once");
}
