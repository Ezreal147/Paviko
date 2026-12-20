use ns2_core::*;
use std::time::Duration as D;
const HELD: [u8; 15] = [255, 0, 1, 0, 0, 0, 8, 128, 0, 8, 128, 48, 0, 0, 0];
fn ms(t: u64) -> D {
    D::from_millis(t)
}
#[test]
fn no_first_frame_on_short_packet() {
    let mut s = Session::default();
    assert_eq!(s.accept(0, ms(20), ms(20), &HELD[..11]), Event::Invalid);
    assert_eq!(s.tick(ms(2999)), Event::Idle);
    assert_eq!(s.tick(ms(3000)), Event::Timeout);
}
#[test]
fn wrap_repeat_and_jump_are_distinct() {
    let mut s = Session::default();
    for (i, c) in [255, 0, 0, 5].into_iter().enumerate() {
        let mut frame = HELD;
        frame[0] = c;
        assert!(matches!(
            s.accept(0, ms(i as u64), ms(i as u64), &frame),
            Event::Input(_)
        ));
    }
    assert_eq!((s.repeats, s.jumps, s.presses), (1, 1, 1));
}
#[test]
fn hold_and_gap_clear_once_and_stop() {
    let mut s = Session::default();
    s.accept(0, ms(1), ms(1), &HELD);
    assert_eq!(s.tick(ms(250)), Event::Idle);
    assert_eq!(s.tick(ms(251)), Event::Neutral);
    assert!(s.current().is_none());
    assert_eq!(s.tick(ms(252)), Event::Idle);
    assert_eq!(s.tick(ms(2001)), Event::Timeout);
    assert_eq!(s.accept(0, ms(2100), ms(2100), &HELD), Event::Ignored);
}
#[test]
fn stale_queue_and_epoch_cannot_resurrect_held_keys() {
    let mut s = Session::default();
    s.accept(0, ms(0), ms(0), &HELD);
    assert_eq!(s.accept(0, ms(1), ms(52), &HELD), Event::Neutral);
    assert_eq!(s.accept(0, ms(50), ms(53), &HELD), Event::Ignored);
    s.invalidate(1, ms(54));
    assert_eq!(s.accept(0, ms(55), ms(55), &HELD), Event::Ignored);
    assert!(matches!(
        s.accept(1, ms(56), ms(56), &HELD),
        Event::Input(_)
    ));
    assert_eq!(s.disconnect(), Event::Neutral);
    assert!(s.current().is_none());
}
#[test]
fn synthetic_edge_stress() {
    for hz in [100, 250, 500] {
        let mut s = Session::default();
        for i in 0..hz * 600 {
            let now = D::from_micros(i * (1000000 / hz));
            let mut f = HELD;
            f[0] = i as u8;
            f[2] = (i % 2) as u8;
            let Event::Input(p) = s.accept(0, now, now, &f) else {
                panic!()
            };
            assert_eq!(
                map(&p, &Profile::default()).buttons,
                if i % 2 == 1 { 4096 } else { 0 }
            );
        }
        assert_eq!(s.presses, hz * 300);
    }
}
