//! The Bluetooth transport against a pretend cutter: no Bluetooth needed.

use std::sync::atomic::{AtomicBool, Ordering};

use super::fake::{self, FakeSystem};
use super::*;
use crate::cutter::{Cameo, CutJob, DryRunTransport, Progress, Status, run_job};
use crate::layout::{LayoutSettings, compute_layout};

fn open(sys: &Arc<FakeSystem>) -> Result<BluetoothTransport, CutterError> {
    BluetoothTransport::open(sys.clone(), &fake::alpha())
}

/// A test cut: no marks to read, and paths long enough to go in many pieces.
fn job() -> CutJob {
    let l = compute_layout(&LayoutSettings::default()).unwrap();
    let mut job = crate::project::test_cut_job(&l, &gpgl::CutSettings::default());
    job.paths = job.paths.iter().cycle().take(job.paths.len() * 40).cloned().collect();
    job
}

#[test]
fn the_handshake_subscribes_then_resets_each_characteristic_then_settles() {
    let sys = Arc::new(FakeSystem::alpha());
    let t = open(&sys).unwrap();
    let init = gpgl::CMD_INIT.to_vec();
    // Indications, as the cutter's characteristics have no notifications: control first.
    assert_eq!(
        sys.cutter.lock().unwrap().writes,
        [
            (fake::CONTROL_CONFIG, vec![2, 0]),
            (fake::READ_CONFIG, vec![2, 0]),
            (fake::CONTROL_VALUE, init.clone()),
            (fake::READ_VALUE, init.clone()),
            (fake::WRITE_VALUE, init),
        ]
    );
    assert_eq!(*sys.slept.lock().unwrap(), [SETTLE]);
    assert_eq!(t.model().name, "Cameo 5 Alpha");
    assert_eq!(t.description(), "Bluetooth: CAMEO 5 ALPHA-728461C");
    // BlueZ didn't have it connected, so there's nothing to give back.
    drop(t);
    assert_eq!(sys.calls(), ["open"]);
}

#[test]
fn commands_go_in_20_byte_pieces_each_written_with_a_response() {
    let sys = Arc::new(FakeSystem::alpha());
    let mut t = open(&sys).unwrap();
    let data = gpgl::encode(&["D1000,2000"; 5]);
    t.write(&data).unwrap();
    let s = sys.cutter.lock().unwrap();
    let pieces = s.written_to(fake::WRITE_VALUE);
    // After the handshake's reset.
    assert_eq!(pieces.iter().skip(1).map(Vec::len).collect::<Vec<_>>(), [20, 20, 15]);
    assert_eq!(pieces.get(1..).unwrap().concat(), data);
}

#[test]
fn a_busy_cutter_is_tried_again_after_a_wait_that_doubles() {
    let sys = Arc::new(FakeSystem::alpha());
    let mut t = open(&sys).unwrap();
    sys.slept.lock().unwrap().clear();
    sys.cutter.lock().unwrap().busy = 3;
    t.write(b"FN0\x03").unwrap();
    let ms = Duration::from_millis;
    assert_eq!(*sys.slept.lock().unwrap(), [ms(100), ms(200), ms(400)]);
    assert_eq!(sys.cutter.lock().unwrap().refused, 3);
    assert!(sys.cutter.lock().unwrap().commands.ends_with(b"FN0\x03"));
    // Busy once more than that: given up on, with nothing taken.
    sys.slept.lock().unwrap().clear();
    sys.cutter.lock().unwrap().busy = 4;
    let before = sys.cutter.lock().unwrap().commands.len();
    let err = t.write(b"TB50,0\x03").unwrap_err();
    assert!(matches!(err, CutterError::Io(_)), "{err:?}");
    assert!(err.to_string().contains("busy"), "{err}");
    assert_eq!(sys.slept.lock().unwrap().len(), 3);
    assert_eq!(sys.cutter.lock().unwrap().commands.len(), before);
}

#[test]
fn answers_come_whole_from_the_read_characteristic_only() {
    let sys = Arc::new(FakeSystem::alpha());
    {
        let mut s = sys.cutter.lock().unwrap();
        // The carriage's "moving" and "stopped" on the control characteristic round each
        // answer, and answers in pieces of 7 bytes.
        s.chatty = true;
        s.piece = 7;
    }
    let mut t = open(&sys).unwrap();
    t.write(&gpgl::CMD_STATUS).unwrap();
    assert_eq!(t.read(Duration::from_secs(2)).unwrap(), b"0\x03", "not the control's \"1\"");
    assert_eq!(t.read(Duration::from_millis(20)).unwrap(), b"");
    assert_eq!(t.events, [b"1\x03".to_vec(), b"0\x03".to_vec()]);

    let mut c = Cameo::new(t);
    assert_eq!(c.status().unwrap(), Status::Ready);
    let info = c.connect().unwrap();
    // 24 bytes, in four pieces.
    assert_eq!(info.firmware, "CAMEO 5 ALPHA V1.02");
    assert_eq!((info.model.as_str(), info.tools.as_str()), ("Cameo 5 Alpha", "AutoBlade in tool 1"));
    assert_eq!(info.connection, "Bluetooth: CAMEO 5 ALPHA-728461C");
}

#[test]
fn a_reply_cut_short_by_the_timeout_is_finished_by_the_next_read() {
    let sys = Arc::new(FakeSystem::alpha());
    let mut t = open(&sys).unwrap();
    // Half an answer has come.
    t.replies.extend_from_slice(b"CAMEO 5 AL");
    assert_eq!(t.read(Duration::from_millis(10)).unwrap(), b"CAMEO 5 AL");
    t.write(b"FG\x03").unwrap();
    assert_eq!(t.read(Duration::from_secs(2)).unwrap(), b"CAMEO 5 ALPHA V1.02    \x03");
}

#[test]
fn a_connection_that_drops_part_way_through_a_job_says_so() {
    let sys = Arc::new(FakeSystem::alpha());
    // Well into the paths.
    sys.cutter.lock().unwrap().drop_after = Some(40);
    let t = open(&sys).unwrap();
    let err = run_job(t, &job(), &AtomicBool::new(false), |_| {}).unwrap_err();
    assert!(matches!(&err, CutterError::Disconnected(n) if n == "CAMEO 5 ALPHA-728461C"), "{err:?}");
    assert!(err.to_string().starts_with("The Bluetooth connection to the cutter CAMEO 5 ALPHA-728461C dropped."), "{err}");
    assert!(String::from_utf8_lossy(&sys.cutter.lock().unwrap().commands).contains("\x03D"), "it was cutting");
}

#[test]
fn a_cutter_that_isnt_paired_is_never_connected() {
    let sys = Arc::new(FakeSystem::alpha());
    sys.survey.lock().unwrap().cutters[0].paired = false;
    let err = open(&sys).unwrap_err();
    assert!(matches!(err, CutterError::NotPaired(_)), "{err:?}");
    assert_eq!(
        err.to_string(),
        "The cutter CAMEO 5 ALPHA-728461C isn't paired with this computer. Pair it in your system's Bluetooth settings, then try again: \
         MagicCraft doesn't pair cutters itself."
    );
    assert!(sys.calls().is_empty(), "not even opened");
}

#[test]
fn bluetooth_off_or_missing_is_said_plainly() {
    let sys = Arc::new(FakeSystem::alpha());
    sys.survey.lock().unwrap().powered = false;
    let err = open(&sys).unwrap_err();
    assert!(matches!(err, CutterError::BluetoothOff), "{err:?}");
    assert!(err.to_string().starts_with("Bluetooth is off. Turn it on in your system's Bluetooth settings"));
    let sys = Arc::new(FakeSystem::none());
    assert!(matches!(open(&sys).unwrap_err(), CutterError::Bluetooth(_)));
    assert!(sys.calls().is_empty());
}

#[test]
fn a_cutter_out_of_reach_or_that_forgot_the_pairing_is_said_plainly() {
    let sys = Arc::new(FakeSystem::alpha());
    *sys.open_error.lock().unwrap() = Some(OpenError::OutOfRange);
    let err = open(&sys).unwrap_err();
    assert!(err.to_string().starts_with("Couldn't reach the cutter CAMEO 5 ALPHA-728461C over Bluetooth. Check it's switched on"), "{err}");
    *sys.open_error.lock().unwrap() = Some(OpenError::PairingLost);
    assert!(matches!(open(&sys).unwrap_err(), CutterError::PairingLost(_)));
    // Gone from what the system knows since it was found.
    let sys = Arc::new(FakeSystem::with(Survey { adapter: true, powered: true, cutters: Vec::new() }));
    assert!(matches!(open(&sys).unwrap_err(), CutterError::OutOfRange(_)));
}

#[test]
fn bluez_lets_go_of_the_cutter_and_has_it_back_after() {
    let sys = Arc::new(FakeSystem::alpha());
    sys.survey.lock().unwrap().cutters[0].connected = true;
    let t = open(&sys).unwrap();
    assert_eq!(sys.calls(), ["disconnect", "open"]);
    drop(t);
    assert_eq!(sys.calls(), ["disconnect", "open", "reconnect"]);
    assert!(sys.survey.lock().unwrap().cutters[0].connected, "as it was found");
    // When the channel doesn't open, BlueZ has it back at once.
    *sys.open_error.lock().unwrap() = Some(OpenError::OutOfRange);
    open(&sys).unwrap_err();
    assert_eq!(sys.calls().get(3..).unwrap(), ["disconnect", "open", "reconnect"]);
}

#[test]
fn a_cutter_whose_name_doesnt_say_is_known_by_its_answer_to_the_version_query() {
    let sys = Arc::new(FakeSystem::alpha());
    let unnamed = BluetoothCutter { name: "Silhouette".into(), model: None, ..fake::alpha() };
    sys.survey.lock().unwrap().cutters = vec![unnamed.clone()];
    sys.cutter.lock().unwrap().version = "CAMEO 5 ALPHA PLUS V1.02    ".into();
    let t = BluetoothTransport::open(sys.clone(), &unnamed).unwrap();
    assert_eq!(t.model().name, "Cameo 5 Alpha Plus");
    drop(t);
    sys.cutter.lock().unwrap().version = "MYSTERY V9.99".into();
    let err = BluetoothTransport::open(sys.clone(), &unnamed).err().unwrap();
    assert_eq!(err.to_string(), "MagicCraft doesn't know this cutter: Silhouette (MYSTERY V9.99).");
}

#[test]
fn stopping_part_way_leaves_the_cutter_as_stopping_on_usb_does() {
    // The same job on a pretend USB cutter and over Bluetooth, stopped once the first piece
    // of paths has gone.
    let run = |t: &mut dyn Transport| {
        let cancel = AtomicBool::new(false);
        let mut seen = Vec::new();
        let r = run_job(t, &job(), &cancel, |p| {
            if matches!(p, Progress::Cutting(done, _) if done > 0) {
                cancel.store(true, Ordering::Relaxed);
            }
            seen.push(p);
        });
        (r, seen)
    };
    let mut usb = DryRunTransport::new();
    let (r, usb_seen) = run(&mut usb);
    assert!(matches!(r, Err(CutterError::Cancelled)), "{r:?}");
    let sys = Arc::new(FakeSystem::alpha());
    let mut bt = open(&sys).unwrap();
    let (r, bt_seen) = run(&mut bt);
    assert!(matches!(r, Err(CutterError::Cancelled)), "{r:?}");
    // The progress went the same way, and after the handshake's reset, the same commands:
    // stopped at the same place, tool lifted and home.
    let cutting = |seen: &[Progress]| seen.iter().filter(|p| matches!(p, Progress::Cutting(..))).cloned().collect::<Vec<_>>();
    assert_eq!(cutting(&bt_seen), cutting(&usb_seen));
    let s = sys.cutter.lock().unwrap();
    assert_eq!(s.commands.get(gpgl::CMD_INIT.len()..).unwrap(), usb.sent.as_slice());
    assert!(String::from_utf8_lossy(&usb.sent).ends_with("L0\x03\\0,0\x03M0,0\x03J0\x03FN0\x03TB50,0\x03"));
    assert!(s.written_to(fake::WRITE_VALUE).iter().all(|p| p.len() <= PIECE));
}

#[test]
fn devices_are_cutters_by_their_service_or_their_name() {
    assert!(is_cutter("CAMEO 5 ALPHA-728461C", &[]));
    assert!(is_cutter("", &["E2088282-4FDE-42F9-BB22-6EC3C7ED8F91".to_owned()]));
    assert!(!is_cutter("Earbuds", &["0000110b-0000-1000-8000-00805f9b34fb".to_owned()]));
}
