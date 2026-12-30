//! Texture filtering for everything drawn in 3D.
//!
//! The original draws with linear filtering. At a modern resolution the
//! detailed grass, road and fence textures also need mipmaps, or they crawl
//! and flicker whenever the camera moves.

use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use std::collections::HashSet;

use crate::paint::{Paint, WholePictures};

/// Building textures are atlases, so stop before neighbours bleed together.
const MAX_LEVELS: u32 = 5;
/// Matches `AlphaMode::Mask` of the map materials.
const CUTOUT: f32 = 0.4;

/// How often a pixel looks at a surface that is seen from the side. On the
/// small screen of a phone more than this is not seen, but costs a sixth of the
/// time for the picture.
const SHARPNESS: u16 = if cfg!(target_os = "android") { 2 } else { 8 };

/// Names of textures that repeat across a surface. All others end at their
/// edges, so that cut-out trees and fences get no line along the top.
#[derive(Resource, Default)]
pub struct Tiles(pub HashSet<String>);

pub fn add_mipmaps(
    mut events: MessageReader<AssetEvent<Image>>,
    asset_server: Res<AssetServer>,
    tiles: Res<Tiles>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<Paint>>,
    mut whole: ResMut<WholePictures>,
) {
    let mut changed = false;
    for event in events.read() {
        let AssetEvent::Added { id } = event else {
            continue;
        };
        // Leaves render targets and font atlases alone.
        let Some(path) = asset_server
            .get_path(*id)
            .filter(|path| path.path().starts_with("textures"))
        else {
            continue;
        };
        let repeats = path
            .path()
            .file_stem()
            .is_some_and(|name| tiles.0.contains(&*name.to_string_lossy()));
        if let Some(mut image) = images.get_mut(*id) {
            if build_mipmaps(&mut image) {
                whole.0.insert(*id);
            }
            if repeats {
                let sampler = image.sampler.get_or_init_descriptor();
                sampler.address_mode_u = ImageAddressMode::Repeat;
                sampler.address_mode_v = ImageAddressMode::Repeat;
            }
            changed = true;
        }
    }
    if changed {
        // Materials keep the texture they were prepared with until touched.
        materials.iter_mut().for_each(drop);
    }
}

/// Whether the picture has no holes: false also if it is left as it is.
pub fn build_mipmaps(image: &mut Image) -> bool {
    let descriptor = &image.texture_descriptor;
    let (width, height) = (descriptor.size.width, descriptor.size.height);
    let supported = matches!(
        descriptor.format,
        TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm
    );
    let Some(data) = image.data.as_mut() else {
        return false;
    };
    if !supported || descriptor.mip_level_count != 1 || data.len() != (width * height * 4) as usize
    {
        return false;
    }

    let cutout = data.chunks_exact(4).any(|pixel| pixel[3] < 255);
    if cutout {
        fill_transparent_colour(data, width as usize, height as usize);
    }
    let target = if cutout { coverage(data, 1.0) } else { 0.0 };

    let mut level = data.clone();
    let mut size = (width as usize, height as usize);
    let mut levels = 1;
    while levels < MAX_LEVELS && size.0.min(size.1) >= 8 {
        level = halve(&level, size);
        size = (size.0 / 2, size.1 / 2);
        levels += 1;
        let mut stored = level.clone();
        if cutout {
            keep_coverage(&mut stored, target);
        }
        data.extend(stored);
    }

    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: SHARPNESS,
        ..default()
    });
    !cutout
}

/// Average 2x2 blocks, weighting colour by alpha so cut-out edges stay clean.
fn halve(pixels: &[u8], (width, height): (usize, usize)) -> Vec<u8> {
    let mut half = Vec::with_capacity(pixels.len() / 4);
    let row = width * 4;
    for rows in pixels.chunks_exact(row * 2).take(height / 2) {
        let (upper, lower) = rows.split_at(row);
        for (upper, lower) in upper.chunks_exact(8).zip(lower.chunks_exact(8)) {
            let block = [&upper[..4], &upper[4..], &lower[..4], &lower[4..]];
            let [a, b, c, d] = block.map(|pixel| [pixel[0] as u32, pixel[1] as u32, pixel[2] as u32, pixel[3] as u32]);
            let alpha = a[3] + b[3] + c[3] + d[3];
            // Most pictures are solid, and then there is nothing to weigh.
            let average = |n: usize| match alpha {
                0 | 1020 => (a[n] + b[n] + c[n] + d[n]) / 4,
                _ => (a[n] * a[3] + b[n] * b[3] + c[n] * c[3] + d[n] * d[3]) / alpha,
            };
            half.extend_from_slice(&[average(0) as u8, average(1) as u8, average(2) as u8, (alpha / 4) as u8]);
        }
    }
    half
}

/// Share of pixels that survive the cut-out test once alpha is scaled.
fn coverage(pixels: &[u8], scale: f32) -> f32 {
    let limit = CUTOUT * 255.0;
    let kept = pixels
        .chunks_exact(4)
        .filter(|pixel| pixel[3] as f32 * scale >= limit)
        .count();
    kept as f32 / (pixels.len() / 4).max(1) as f32
}

/// Averaging thins out leaves and fences; scale alpha until as much remains.
fn keep_coverage(pixels: &mut [u8], target: f32) {
    let (mut low, mut high) = (0.25f32, 8.0f32);
    for _ in 0..10 {
        let middle = (low + high) / 2.0;
        if coverage(pixels, middle) < target {
            low = middle;
        } else {
            high = middle;
        }
    }
    for pixel in pixels.chunks_exact_mut(4) {
        pixel[3] = (pixel[3] as f32 * high).min(255.0) as u8;
    }
}

/// Linear filtering reads the colour of invisible pixels next to visible ones.
fn fill_transparent_colour(pixels: &mut [u8], width: usize, height: usize) {
    let mut known: Vec<bool> = pixels.chunks_exact(4).map(|pixel| pixel[3] > 0).collect();
    for _ in 0..4 {
        let mut filled = Vec::new();
        for index in (0..known.len()).filter(|index| !known[*index]) {
            let (x, y) = (index % width, index / width);
            let mut sum = [0u32; 3];
            let mut count = 0;
            for neighbour in [
                (x > 0).then(|| index - 1),
                (x + 1 < width).then_some(index + 1),
                (y > 0).then(|| index - width),
                (y + 1 < height).then_some(index + width),
            ]
            .into_iter()
            .flatten()
            .filter(|neighbour| known[*neighbour])
            {
                count += 1;
                for channel in 0..3 {
                    sum[channel] += pixels[neighbour * 4 + channel] as u32;
                }
            }
            if count > 0 {
                filled.push((index, sum.map(|channel| (channel / count) as u8)));
            }
        }
        for (index, colour) in filled {
            known[index] = true;
            pixels[index * 4..index * 4 + 3].copy_from_slice(&colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension};

    fn image(pixels: Vec<u8>, size: u32) -> Image {
        Image::new(
            Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        )
    }

    #[test]
    fn mip_chain_has_the_size_the_gpu_expects() {
        let mut texture = image(vec![200; 64 * 64 * 4], 64);
        build_mipmaps(&mut texture);
        let levels = texture.texture_descriptor.mip_level_count;
        let expected: usize = (0..levels).map(|l| ((64 >> l) * (64 >> l) * 4) as usize).sum();
        assert_eq!(levels, MAX_LEVELS);
        assert_eq!(texture.data.unwrap().len(), expected);
    }

    #[test]
    fn thin_cutouts_survive_in_the_distance() {
        // One visible column in four, like a fence.
        let pixels: Vec<u8> = (0..64 * 64)
            .flat_map(|i| [90, 90, 90, if i % 4 == 0 { 255 } else { 0 }])
            .collect();
        let mut texture = image(pixels, 64);
        build_mipmaps(&mut texture);
        let data = texture.data.unwrap();
        let last = &data[data.len() - 4 * 4 * 4..];
        assert!(coverage(last, 1.0) >= 0.25);
    }
}
