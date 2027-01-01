use pam_codec::*;
use std::sync::Arc;

fn file(version: i32) -> PamInfo {
    PamInfo {
        version,
        frame_rate: 24,
        position: [-1.05, 1.],
        size: [3276.75, 9.],
        images: vec![ImageDef {
            name: "add$A|B".into(),
            size: (version >= 4).then_some([4, 5]),
            transform: if version == 1 {
                [0.125, 1., 2.].into()
            } else {
                [1., 2., 3., 4., 5., 6.].into()
            },
        }],
        sprites: vec![],
        main_sprite: Some(SpriteDef::new(version, "root", 24.)),
    }
}

fn frame(p: &mut PamInfo) -> &mut FrameDelta {
    p.main_sprite.as_mut().unwrap().frame_mut(0).unwrap()
}

fn encode(p: &PamInfo) -> Vec<u8> {
    let mut out = Vec::new();
    encode_pam(p, &mut out).unwrap();
    out
}

fn rejected(p: &PamInfo, field: &str) {
    let mut b = Vec::new();
    let e = encode_pam(p, &mut b).unwrap_err().to_string();
    assert!(b.is_empty() && e.contains(field), "{e}");
}

#[test]
fn versions_keep_their_own_fields_and_wire_order() {
    for v in 1..=6 {
        let mut p = file(v);
        p.sprites.push(SpriteDef::new(v, "child", 24.));
        let f = frame(&mut p);
        f.additions.push(AddObject::new(0, 0, false));
        f.moves.push(MoveObject::new(0, [0., 0., 0.]));
        f.commands.push(FrameCommand {
            name: "PlaySample".into(),
            argument: "arg".into(),
        });
        f.stop = true;
        f.label = Some("水".into());
        let bytes = encode(&p);
        let decoded = decode_pam_bytes(&bytes).unwrap();
        assert_eq!(p, decoded);
        assert_eq!(decoded.sprites[0].frame_rate, (v >= 4).then_some(24.));
        assert_eq!(encode(&decoded), bytes);
        assert_eq!(
            decoded.main_sprite.unwrap().frame_rate,
            (v >= 4).then_some(24.)
        );
        if v >= 2 {
            let offset = 19 + 2 + p.images[0].name.len() + if v >= 4 { 4 } else { 0 };
            for (i, n) in [1i32, 3, 2, 4].into_iter().enumerate() {
                assert_eq!(
                    bytes[offset + i * 4..offset + i * 4 + 4],
                    (n * 1310720).to_le_bytes()
                );
            }
        }
    }
}

#[test]
fn v6_keeps_both_strings_in_the_client_order() {
    let mut p = file(6);
    p.images.clear();
    p.main_sprite.as_mut().unwrap().lookup_name = Some("second".into());
    let b = encode(&p);
    assert_eq!(&b[22..36], b"\x04\x00root\x06\x00second");
    assert_eq!(decode_pam_bytes(&b).unwrap(), p);
    let mut named = p.main_sprite.take().unwrap();
    named.lookup_name = Some("MAIN".into());
    p.sprites = vec![SpriteDef::new(6, "Main", 30.), named.clone(), named];
    assert_eq!(p.lookup_sprite(""), Some(2));
    assert_eq!(p.lookup_sprite("Main"), Some(2));
    assert_eq!(p.lookup_sprite("absent"), Some(0));
    assert_eq!(decode_pam_bytes(&encode(&p)).unwrap(), p);
}

#[test]
fn short_translations_and_long_negative_offsets_decode() {
    let mut p = file(6);
    let f = frame(&mut p);
    f.additions.push(AddObject::new(7, 0, false));
    f.moves.push(MoveObject::new(7, [-1., 2.]));
    let mut b = encode(&p);
    b.truncate(b.len() - 10);
    b.extend_from_slice(&[7, 0, 236, 255, 40, 0]);
    assert_eq!(decode_pam_bytes(&b).unwrap(), p);
    frame(&mut p).moves[0].transform = [-20_000., 9_000.].into();
    assert_eq!(decode_pam_bytes(&encode(&p)).unwrap(), p);
}

#[test]
fn sentinel_values_are_unambiguous() {
    for n in [254, 255, 256] {
        let mut p = file(6);
        p.images.resize(257, p.images[0].clone());
        let mut next = FrameDelta::default();
        let f = frame(&mut p);
        for i in 0..n {
            let index = match i {
                0 => 1022,
                1 => 1023,
                2 => 2046,
                3 => 2047,
                _ => i + 4096,
            };
            next.removals.push(RemoveObject {
                object_index: index,
            });
            f.additions
                .push(AddObject::new(index, (i + 1) as u32, false));
            f.moves
                .push(MoveObject::new(index, [1., 2., 3., 4., 5., 6.]));
        }
        p.main_sprite.as_mut().unwrap().frames.push(next.into());
        assert_eq!(decode_pam_bytes(&encode(&p)).unwrap(), p);
    }
    let mut p = file(5);
    p.images.resize(257, p.images[0].clone());
    frame(&mut p).additions.push(AddObject::new(0, 255, false));
    assert_eq!(decode_pam_bytes(&encode(&p)).unwrap(), p);
    assert!(p.validate_for(ClientTarget::International).is_err());
    frame(&mut p).additions[0].resource_index = 256;
    rejected(&p, "resource_index");
}

#[test]
fn stream_and_document_have_distinct_end_checks() {
    let p = file(6);
    let data = encode(&p);
    for n in 0..data.len() {
        assert!(decode_pam_bytes(&data[..n]).is_err());
    }
    let mut b = data.clone();
    b.push(19);
    let mut slice = &b[..];
    assert_eq!(decode_pam(&mut slice).unwrap(), p);
    assert_eq!(slice, [19]);
    assert!(matches!(decode_pam_bytes(&b), Err(Error::TrailingBytes(1))));
    let mut b = data.clone();
    b[21] = 255;
    assert!(
        decode_pam_bytes(&b)
            .unwrap_err()
            .to_string()
            .contains("UTF-8")
    );
    let mut b = data.clone();
    *b.last_mut().unwrap() = 0x40;
    assert!(
        decode_pam_bytes(&b)
            .unwrap_err()
            .to_string()
            .contains("flags")
    );
    let mut b = data;
    b[17..19].copy_from_slice(&(-1i16).to_le_bytes());
    assert!(decode_pam_bytes(&b).is_err());
}

#[test]
fn truncated_command_reports_the_exact_record() {
    let mut pam = file(6);
    frame(&mut pam).commands = ["first", "second"]
        .map(|name| FrameCommand {
            name: name.into(),
            argument: "value".into(),
        })
        .into();
    let mut data = encode(&pam);
    data.pop();
    let err = decode_pam_bytes(&data).unwrap_err().to_string();
    assert!(err.contains("main_sprite: frames[0]: commands[1]"), "{err}");
}

#[test]
fn target_specific_restrictions_do_not_strip_fields() {
    use ClientTarget::*;
    let mut p = file(6);
    let f = frame(&mut p);
    f.additions.push(AddObject::new(0, 0, false));
    f.moves.push(MoveObject::new(0, [0., 0.]));
    for kind in 0..5 {
        let mut q = p.clone();
        let f = frame(&mut q);
        match kind {
            0 => f.additions[0].preload_frames = 1,
            1 => f.additions[0].time_scale = 65537. / 65536.,
            2 => f.moves[0].animation_frame_override = Some(2),
            3 => {
                f.moves[0].source_rectangle = Some(Rectangle {
                    position: [0., 0.],
                    size: [2., 3.],
                })
            }
            _ => {
                let s = q.main_sprite.as_mut().unwrap();
                s.frames.push(Arc::default());
                s.work_area = Some(WorkArea { start: 1, span: 0 });
            }
        }
        assert_eq!(decode_pam_bytes(&encode(&q)).unwrap(), q);
        assert_eq!(q.validate_for(International).is_ok(), kind != 3);
        assert_eq!(q.validate_for(China).is_ok(), kind != 3);
        assert!(q.validate_for(ChinaSeedPreview).is_err());
    }
    for n in [0, 1, 10_000, 10_001] {
        p.main_sprite
            .as_mut()
            .unwrap()
            .frames
            .resize(n, Arc::default());
        assert_eq!(p.validate_for(China).is_ok(), matches!(n, 1 | 10000));
    }
}

#[test]
fn invalid_records_fail_before_writing() {
    let mut p = file(6);
    p.frame_rate = 256;
    rejected(&p, "frame_rate");
    p.frame_rate = 24;
    frame(&mut p).label = Some("a".repeat(32768));
    rejected(&p, "label");
    frame(&mut p).label = None;
    frame(&mut p).additions.push(AddObject::new(-1, 0, false));
    rejected(&p, "object_index");
    frame(&mut p).additions[0].object_index = 1;
    frame(&mut p).additions[0].preload_frames = 32768;
    rejected(&p, "preload_frames");
    frame(&mut p).additions[0].preload_frames = 0;
    frame(&mut p).moves.push(MoveObject::new(0, [0., 0.]));
    rejected(&p, "missing object");
    frame(&mut p).moves[0].object_index = 1;
    frame(&mut p).moves[0].color = Some([1.1, 0., 0., 1.]);
    rejected(&p, "color");
    frame(&mut p).moves[0].color = None;
    frame(&mut p).moves[0].transform = [1.0, f64::NAN].into();
    rejected(&p, "translation");
    frame(&mut p).moves[0].transform = [1., 1.].into();
    frame(&mut p).additions[0].resource_index = 9;
    rejected(&p, "resource_index");
    frame(&mut p).additions.clear();
    frame(&mut p).moves.clear();
    p.sprites.push(SpriteDef::new(6, "other", 30.));
    p.sprites[0]
        .frame_mut(0)
        .unwrap()
        .additions
        .push(AddObject::new(0, 0, true));
    rejected(&p, "cycle");
}

#[test]
fn text_schema_rejects_obsolete_keys_and_malformed_transforms() {
    for bad in ["[]", "[1]", "[1,2,3,4]", "[1,2,3,4,5]", "[1,2,3,4,5,6,7]"] {
        assert!(serde_json::from_str::<Transform>(bad).is_err());
    }
    for key in ["command", "append", "change", "remove"] {
        assert!(serde_json::from_value::<FrameDelta>(serde_json::json!({key:[]})).is_err());
    }
    let mut p = file(6);
    let f = frame(&mut p);
    f.additions.push(AddObject::new(0, 0, false));
    f.commands.push(FrameCommand {
        name: "launch".into(),
        argument: "Ω".into(),
    });
    let text = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<PamInfo>(&text).unwrap(), p);
}

#[test]
fn old_positional_records_are_not_a_text_schema() {
    assert!(serde_json::from_str::<WorkArea>("[3,4]").is_err());
    assert!(serde_json::from_str::<FrameCommand>(r#"["play","effect"]"#).is_err());
    assert!(serde_json::from_str::<FrameDelta>(r#"{"commands":[["play","effect"]]}"#).is_err());
    assert!(serde_json::from_str::<WorkArea>(r#"{"start":3,"span":4,"extra":1}"#).is_err());
}

#[test]
fn invalid_main_presence_and_inactive_object_references_are_rejected() {
    let mut p = file(6);
    p.images.clear();
    let mut data = encode(&p);
    data[21] = 2;
    assert!(
        decode_pam_bytes(&data)
            .unwrap_err()
            .to_string()
            .contains("main_sprite")
    );
    frame(&mut p)
        .removals
        .push(RemoveObject { object_index: 0 });
    rejected(&p, "missing object");

    let mut p = file(6);
    let id = i32::MAX - 1;
    frame(&mut p).additions.push(AddObject::new(id, 0, false));
    p.main_sprite.as_mut().unwrap().frames.push(
        FrameDelta {
            removals: vec![RemoveObject { object_index: id }],
            moves: vec![MoveObject::new(id, [2., 3.])],
            ..Default::default()
        }
        .into(),
    );
    let err = p.validate().unwrap_err().to_string();
    for keyword in [
        "main_sprite",
        "frames[1]",
        "moves[0]",
        "2147483646",
        "object_index",
    ] {
        assert!(err.contains(keyword), "{err}");
    }
    p.main_sprite
        .as_mut()
        .unwrap()
        .frame_mut(1)
        .unwrap()
        .additions
        .push(AddObject::new(id, 0, false));
    assert_eq!(decode_pam_bytes(&encode(&p)).unwrap(), p);
}

#[test]
fn quantized_defaults_and_signed_limits_survive_round_trip() {
    let mut p = file(6);
    let f = frame(&mut p);
    f.additions.push(AddObject {
        instance_name: Some("".into()),
        time_scale: 65537. / 65536.,
        preload_frames: i16::MIN.into(),
        ..AddObject::new(0, 0, false)
    });
    f.moves.push(MoveObject {
        animation_frame_override: Some(i16::MAX.into()),
        color: Some([0., 1., 1. / 255., 254. / 255.]),
        ..MoveObject::new(0, [0., i32::MIN as f64 / 20., i32::MAX as f64 / 20.])
    });
    assert_eq!(decode_pam_bytes(&encode(&p)).unwrap(), p);
    frame(&mut p).additions[0].time_scale = 1. + 0.49 / 65536.;
    assert_eq!(
        decode_pam_bytes(&encode(&p))
            .unwrap()
            .main_sprite
            .unwrap()
            .frames[0]
            .additions[0]
            .time_scale,
        1.
    );
    frame(&mut p).moves[0].transform = [i32::MAX as f64 / 20. + 0.05, 0.].into();
    rejected(&p, "translation");
}
