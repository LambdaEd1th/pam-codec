# pam-codec

Read, edit and write PopCap Animation (PAM) versions 1–6 in pure Rust.
The crate has no renderer, UI or game runtime dependency.

```toml
[dependencies]
pam-codec = { git = "https://github.com/LambdaEd1th/pam-codec.git", version = "0.2" }
```

## Read and write

```rust
use pam_codec::{decode_pam_bytes, encode_pam, ClientTarget};

fn edit(bytes: &[u8]) -> pam_codec::Result<Vec<u8>> {
    let mut pam = decode_pam_bytes(bytes)?;
    if let Some(main) = &mut pam.main_sprite {
        for label in main.label_ranges() {
            println!("{} {}..={}", label.name, label.begin, label.end);
        }
        if let Some(frame) = main.frame_mut(0) {
            frame.label = Some("intro".into());
        }
    }
    pam.validate_for(ClientTarget::International)?;
    let mut output = Vec::new();
    encode_pam(&pam, &mut output)?;
    Ok(output)
}
```

Use `decode_pam_bytes` for a complete file. It rejects trailing data.
`decode_pam(&mut reader)` consumes one animation from a stream.
`encode_pam` validates the document before writing. It keeps zero-angle
rotations distinct from translations and uses long coordinates for moves.
Input using short coordinates can be rewritten with a different byte layout.

## Animation model

- `PamInfo` contains `images`, `sprites` and an optional `main_sprite`.
  If the main timeline is absent, `lookup_sprite("")` tries the last
  case-insensitive match for `main` and falls back to the first sprite.
- `SpriteDef` stores `lookup_name` and `frame_rate` from v4 onward.
  Version 6 adds a separate `blend_key` **before** the lookup name.
  `display_name()` prefers a nonempty blend key.
- `WorkArea { start, span }` is present from v5. Both endpoints are included.
  A span of zero covers one frame. Call `insert` or `remove` with the original
  frame count when changing a timeline.
- `FrameDelta` applies `removals`, `additions` and `moves` in order. An
  `object_index` addresses a live instance. An addition selects an image or
  sprite by `is_sprite` and `resource_index`. Cloning shares immutable frame
  records. Use `SpriteDef::frame_mut` to change a single frame.
- `label_ranges()` returns inclusive ranges in frame order. Lookup keeps
  the first case-insensitive occurrence and follows the client's adjacent
  label rule. The `stop` flag independently controls playback.
- `Transform` stores translation, rotation or matrix values inline. Use
  `matrix()` for images and `move_matrix(version)` for moves, including
  the reversed rotation sign in v2.
- `parse_image_reference("add$leaf[2]|IMAGE_LEAF")` yields the file name
  `leaf`, the resource name `IMAGE_LEAF` and an additive blend flag. Keep
  `ImageDef::name` unchanged to preserve the original reference.

## Validation and text interchange

After deserializing with Serde, call `PamInfo::validate()` for binary limits,
references and cycles. Version 0.2 uses the new field names exclusively.
Work areas use named fields. Commands retain order, spelling and arguments.

```json
{
  "blend_key": "body",
  "lookup_name": "main",
  "frame_rate": 30.0,
  "work_area": { "start": 0, "span": 0 },
  "frames": [
    { "label": "intro", "commands": [{ "name": "event", "argument": "ready" }] }
  ]
}
```

`validate_for` also checks the selected PvZ2 reader. For previously validated
data, `ClientTarget::check_limits` checks only the additional rules.

| Target | Additional restrictions |
| --- | --- |
| `International` | No source rectangles in any version. No resource index 255 in v1–5 |
| `China` | Same restrictions and 1–10,000 frames per sprite |
| `ChinaSeedPreview` | Chinese limits, zero work-area start, no preload, unit time scale and absent or zero frame override |

These checks cover observed loading constraints. They do not simulate game
events, image loading or playback.

## Tests

Run `cargo test --all-features` and
`cargo clippy --all-targets --all-features -- -D warnings`.
The integration tests compare the repository's `sample/` PAMs byte for byte.
Set `PAM_CODEC_SAMPLE_DIR` to test another directory recursively.
The package excludes the sample assets.

## License

[AGPL-3.0-or-later](LICENSE).
