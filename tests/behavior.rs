use pam_codec::*;
use std::{collections::BTreeMap, sync::Arc};

fn labels(names: &[&str]) -> SpriteDef {
    SpriteDef {
        frames: names
            .iter()
            .map(|&s| {
                FrameDelta {
                    label: (!s.is_empty()).then(|| s.to_owned()),
                    ..Default::default()
                }
                .into()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn labels_survive_stop_and_eof_and_keep_first_spelling() {
    let mut s = labels(&["Water", "", "WATER", "other", ""]);
    s.frame_mut(0).unwrap().stop = true;
    let l = s.label_ranges();
    assert_eq!(
        l,
        [
            FrameLabel {
                name: "Water".into(),
                begin: 0,
                end: 2
            },
            FrameLabel {
                name: "other".into(),
                begin: 3,
                end: 4
            },
        ]
    );
    assert_eq!(labels(&["animation", "", "idle"]).label_ranges()[0].end, 1);
    assert_eq!(labels(&["start", "z", "A"]).label_ranges()[0].end, 1);
}

// Independent specification of the client's ordered name lookup, including
// its strict comparison with the inclusive end of the previous candidate.
#[test]
fn label_ranges_match_ordered_lookup_for_consecutive_boundaries() {
    for mut n in 0..5usize.pow(6) {
        let names = std::array::from_fn::<_, 6, _>(|_| {
            let s = ["", "a", "B", "c", "D"][n % 5];
            n /= 5;
            s
        });
        let mut table = BTreeMap::new();
        for (i, name) in names.iter().enumerate() {
            if !name.is_empty() {
                table.entry(name.to_ascii_uppercase()).or_insert(i);
            }
        }
        let ranges = labels(&names).label_ranges();
        assert_eq!(ranges.len(), table.len());
        for label in ranges {
            let mut end = None;
            for &candidate in table.values() {
                if candidate > label.begin && end.is_none_or(|prev| candidate < prev) {
                    end = Some(candidate - 1);
                }
            }
            assert_eq!(label.end, end.unwrap_or(names.len() - 1), "{names:?}");
        }
    }
}

#[test]
fn full_area_and_custom_area_follow_edits() {
    let mut full = WorkArea::full(1);
    assert_eq!(full, WorkArea { start: 0, span: 0 });
    full.insert(1, 1);
    assert_eq!(full.frame_count(), 2);
    full.remove(1, 2);
    assert_eq!(full.frame_count(), 1);
    let original = WorkArea { start: 3, span: 4 };
    let mut a = original;
    a.insert(11, 12);
    assert_eq!(a, original);
    a.insert(3, 13);
    assert_eq!((a.start, a.end_inclusive()), (4, 8));
    a.insert(5, 14);
    assert_eq!(a.frame_count(), 6);
    a.remove(1, 15);
    a.remove(5, 14);
    assert_eq!(a, original);
    let mut last = WorkArea { start: 7, span: 0 };
    last.remove(7, 8);
    assert_eq!(last, WorkArea { start: 6, span: 0 });
}

#[test]
fn reference_keeps_name_fallback_and_blend_independent() {
    let r = parse_image_reference("ADD$star[3,2]|IMAGE_STAR");
    assert_eq!(r.candidates().collect::<Vec<_>>(), ["star", "IMAGE_STAR"]);
    assert!(r.additive);
    let r = parse_image_reference("atlas$shadow(12)[2]|alt");
    assert_eq!(r.file_name, "shadow");
    assert!(!r.additive);
    assert!(!parse_image_reference("paddle|IMAGE_ADD").additive);
    assert_eq!(parse_image_reference("ä🌿[2]").file_name, "ä🌿");
}

#[test]
fn version_two_reverses_only_angular_moves() {
    let a = Transform::Rotation([1., 4., -5.]);
    let v1 = a.move_matrix(1);
    let v2 = a.move_matrix(2);
    let v3 = a.move_matrix(3);
    assert_eq!(v1, v3);
    assert_eq!(v2, [v1[0], -v1[1], -v1[2], v1[3], 4., -5.]);
    assert_eq!(Transform::Matrix(v1).move_matrix(2), v1);
}

#[test]
fn edits_share_unchanged_frames() {
    let mut sp = labels(&["first", "second"]);
    let saved = sp.clone();
    sp.frame_mut(0).unwrap().label = None;
    assert_eq!(saved.frames[0].label.as_deref(), Some("first"));
    assert!(Arc::ptr_eq(&saved.frames[1], &sp.frames[1]));
}

#[test]
fn editing_a_display_name_preserves_the_other_v6_field() {
    let mut sprite = SpriteDef::new(6, "layer", 30.);
    sprite.lookup_name = Some("main".into());
    *sprite.display_name_mut().unwrap() = "leaf".into();
    assert_eq!(sprite.blend_key.as_deref(), Some("leaf"));
    assert_eq!(sprite.lookup_name.as_deref(), Some("main"));
    sprite.blend_key = Some(String::new());
    *sprite.display_name_mut().unwrap() = "secondary".into();
    assert_eq!(sprite.lookup_name.as_deref(), Some("secondary"));
    assert_eq!(sprite.blend_key.as_deref(), Some(""));
    assert!(SpriteDef::new(3, "", 30.).display_name_mut().is_none());
}
