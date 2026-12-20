use ns2_core::*;

#[test]
fn only_standard_pro_advertisements() {
    let mut data = [0u8; 24];
    data[..9].copy_from_slice(&[1, 0, 3, 0x7e, 5, 0x69, 0x20, 0, 1]);
    assert!(is_pro(0x0553, &data));
    assert!(!is_pro(0x0553, &data[..7]));
    assert!(!is_pro(0, &data));
    data[9] = 0x81;
    assert!(!is_pro(0x0553, &data));
    data[9] = 0;
    data[10] = 1;
    assert!(!is_pro(0x0553, &data));
    data[10] = 0;
    data[5] = 0x67;
    assert!(!is_pro(0x0553, &data));
}
fn packet() -> [u8; 15] {
    [
        255, 0x26, 1, 0, 0, 0, 8, 128, 0xbc, 0x3a, 0x12, 0x30, 0, 0, 0,
    ]
}
#[test]
fn no_usb_id_and_packed_sticks() {
    let p = decode(&packet()).unwrap();
    assert_eq!(p.counter, 255);
    assert_eq!(p.battery, Some(9));
    assert_eq!(p.buttons, B);
    assert_eq!(p.sticks, [2048, 2048, 0xabc, 0x123]);
    let mut buf = packet();
    buf[1] = 0x3c;
    assert_eq!(decode(&buf).unwrap().battery, None);
}
#[test]
fn reject_truncation_and_unknown_layout() {
    let mut p = packet();
    for n in 0..15 {
        assert!(decode(&p[..n]).is_none());
    }
    p[14] = 40;
    assert!(decode(&p).is_none());
    let mut full = [0; 63];
    full[..15].copy_from_slice(&p);
    assert!(decode(&full).is_some());
    assert!(decode(&full[..54]).is_none());
    full[14] = 17;
    assert!(decode(&full).is_none());
}
#[test]
fn maps_all_physical_buttons() {
    for (bit, want) in [
        0x1000, 0x2000, 0x4000, 0x8000, 0x200, 0, 0x10, 0x80, 2, 8, 4, 1, 0x100, 0, 0x20, 0x40, 0,
        0, 0, 0, 0,
    ]
    .into_iter()
    .enumerate()
    {
        let mut p = decode(&packet()).unwrap();
        p.buttons = 1 << bit;
        let x = map(&p, &Profile::default());
        assert_eq!(x.buttons, want, "{bit}");
        assert_eq!(
            x.triggers,
            [
                if bit == 13 { 255 } else { 0 },
                if bit == 5 { 255 } else { 0 }
            ]
        );
    }
}
#[test]
fn position_letter_and_merged_sources() {
    let mut p = decode(&packet()).unwrap();
    let mut cfg = Profile {
        extra: [Some(Target::A), Some(Target::A), Some(Target::Rs)],
        ..Profile::default()
    };
    for b in [B | GL | GR, GL, GR, B] {
        p.buttons = b;
        assert_eq!(map(&p, &cfg).buttons, 0x1000);
    }
    cfg.by_letter = true;
    for (button, want) in [
        (B, 0x2000),
        (A, 0x1000),
        (X, 0x4000),
        (Y, 0x8000),
        (C, 0x80),
        (0, 0),
    ] {
        p.buttons = button;
        assert_eq!(map(&p, &cfg).buttons, want);
    }
}
#[test]
fn radial_deadzone_calibration_and_saturation() {
    let mut p = decode(&packet()).unwrap();
    let mut cfg = Profile::default();
    p.sticks = [2200, 2048, 2048, 0];
    assert_eq!(map(&p, &cfg).sticks, [0, 0, 0, -32768]);
    p.sticks = [2200, 2200, 4095, 4095];
    let [x, y, u, v] = map(&p, &cfg).sticks;
    assert!(x > 0 && x == y && u == v && (23169..23172).contains(&u));
    cfg.axes[0] = Axis::new(400, 1900, 3600).unwrap();
    assert!(Axis::new(0, 0, 2000).is_none());
    p.sticks = [3600, 2048, 2048, 4095];
    assert_eq!(map(&p, &cfg).sticks, [32767, 0, 0, 32767]);
}
#[test]
fn empty_padded_frame_cannot_drive_sticks() {
    assert!(decode(&[0; 63]).is_none());
    assert!(decode(&[0; 15]).is_none());
    let mut p = packet();
    p[11] = 0x38;
    assert!(decode(&p).is_some());
}
