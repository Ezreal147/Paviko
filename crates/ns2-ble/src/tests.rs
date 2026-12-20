use super::*;
#[test]
fn selection_is_explicit_when_ambiguous() {
    let mut list = Vec::new();
    let mut a = Candidate {
        addr: 1,
        kind: BluetoothAddressType::Public,
        rssi: -60,
    };
    assert!(choose(&list, None).is_err());
    remember(&mut list, a);
    a.rssi = -39;
    remember(&mut list, a);
    assert_eq!(choose(&list, None).unwrap().rssi, -39);
    a.addr = 2;
    remember(&mut list, a);
    assert!(choose(&list, None).is_err());
    assert!(choose(&list, Some(0)).is_err());
    assert_eq!(choose(&list, Some(2)).unwrap().addr, 2);
}
#[test]
fn overflow_signals_before_queue_and_stale_epoch_is_identifiable() {
    let (pipe, mut stream) = channel();
    for _ in 0..33 {
        pipe.send(Frame::new(Duration::ZERO));
    }
    assert_eq!(*stream.reset.borrow_and_update(), 1);
    assert_eq!(stream.frames.try_recv().unwrap().epoch, 0);
    while stream.frames.try_recv().is_ok() {}
    pipe.send(Frame::new(Duration::ZERO));
    assert_eq!(stream.frames.try_recv().unwrap().epoch, 1);
}
#[test]
fn full_or_partial_reports_mask_unused_bytes() {
    let mut f = Frame::new(Duration::ZERO);
    f.len = 63;
    f.bytes.fill(0xee);
    f.redact();
    assert_eq!(f.bytes[14], 0xee);
    assert_eq!(f.bytes[15..], [0; 48]);
}
