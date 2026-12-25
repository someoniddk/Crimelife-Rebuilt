//! What changes in town while it snows (`Clock::snowing`).
//!
//! The original has a grey sky and decorated trees from the 25th to the 29th
//! of December, and Santa hats, which are in `npcs.rs`. Its ground stays as
//! green as ever; the snow that lies on it here is made by `tools/make_snow.py`.

use crate::modelfmt::asset;

/// The picture to draw in place of one of the town's: the ground under snow
/// and `tex_tree2_christmas`; the same picture for all else.
pub fn ground(texture: &str, snowing: bool) -> String {
    if !snowing {
        return texture.to_string();
    }
    if texture == "b_tex_tree2" {
        return "b_tex_tree2_christmas".to_string();
    }
    let snowy = format!("snow/{texture}");
    if asset(&format!("textures/{snowy}.png")).is_file() {
        snowy
    } else {
        texture.to_string()
    }
}

/// `obj_SkySea` draws `background1952` instead of `back_sky`.
pub fn sky(snowing: bool) -> &'static str {
    if snowing { "b_background1952" } else { "b_back_sky" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelfmt::asset_root;

    #[test]
    fn the_ground_changes_only_while_it_snows() {
        for ground_picture in ["b_back_roads1", "b_back_roads2", "b_background1424", "cl2_s196_0"] {
            assert_eq!(ground(ground_picture, false), ground_picture);
            assert_eq!(ground(ground_picture, true), format!("snow/{ground_picture}"));
        }
        assert_eq!(ground("b_tex_tree2", false), "b_tex_tree2");
        assert_eq!(ground("b_tex_tree2", true), "b_tex_tree2_christmas");
        // Houses and the sea stay as they are.
        for other in ["b_background9", "s_tex_seaside_0"] {
            assert_eq!(ground(other, true), other);
        }
    }

    /// The models wrap round both alike, so they have the same size, and the
    /// same holes.
    #[test]
    fn snowy_pictures_fit_in_place_of_the_others() {
        let textures = asset_root().join("textures");
        let mut count = 0;
        for entry in std::fs::read_dir(textures.join("snow")).unwrap().flatten() {
            let name = entry.file_name();
            let snowy = image::open(entry.path()).unwrap().to_rgba8();
            let bare = image::open(textures.join(&name)).unwrap().to_rgba8();
            assert_eq!(snowy.dimensions(), bare.dimensions(), "{name:?}");
            assert!(snowy.pixels().zip(bare.pixels()).all(|(a, b)| a.0[3] == b.0[3]), "{name:?}");
            let light = |image: &image::RgbaImage| {
                image.pixels().map(|pixel| pixel.0[..3].iter().map(|c| *c as u64).sum::<u64>()).sum::<u64>()
            };
            assert!(light(&snowy) > light(&bare), "{name:?} has no snow");
            count += 1;
        }
        assert!(count >= 50, "only {count} pictures");
        for picture in [sky(true), sky(false), "b_tex_tree2_christmas"] {
            assert!(textures.join(format!("{picture}.png")).is_file(), "{picture}");
        }
    }
}
