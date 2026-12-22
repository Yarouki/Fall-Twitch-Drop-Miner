//! Tray icons with a state: the app icon with a coloured dot in the lower right corner.

/// Red, green and blue.
pub type Rgb = [u8; 3];

/// Fall works: a drop is mined or a channel is watched for points.
pub const GREEN: Rgb = [0x5f, 0xd0, 0x8a];
/// Fall is paused.
pub const AMBER: Rgb = [0xf0, 0xb8, 0x4a];
/// Something needs a look.
pub const RED: Rgb = [0xef, 0x6b, 0x62];
/// The ring around the dot, so it stands out on a light and on a dark taskbar.
const RING: Rgb = [0x16, 0x16, 0x1c];
/// Bytes of one pixel: red, green, blue, alpha (not premultiplied).
const PIXEL: usize = 4;

/// Width of the coloured dot, as a share of the icon's width.
const DOT_WIDTH: f32 = 0.38;
/// Width of the ring around it, as a share of the icon's width.
const RING_WIDTH: f32 = 0.05;

/// `rgba`, the pixels of an icon `width` wide from top to bottom, with a dot of `colour` whose
/// ring touches the right and the lower edge.
pub fn with_dot(rgba: &[u8], width: u32, colour: Rgb) -> Vec<u8> {
    let mut out = rgba.to_vec();
    let row = width as usize * PIXEL;
    if row == 0 {
        return out;
    }
    let size = width as f32;
    let dot = size * DOT_WIDTH / 2.0;
    let ring = dot + size * RING_WIDTH;
    let (centre_x, centre_y) = (size - ring, (rgba.len() / row) as f32 - ring);
    for (y, line) in out.chunks_exact_mut(row).enumerate() {
        for (x, pixel) in line.as_chunks_mut().0.iter_mut().enumerate() {
            let distance = (x as f32 + 0.5 - centre_x).hypot(y as f32 + 0.5 - centre_y);
            paint(pixel, RING, coverage(ring, distance));
            paint(pixel, colour, coverage(dot, distance));
        }
    }
    out
}

/// How much of a pixel `distance` away from the centre a circle of `radius` covers, 0 to 1. The
/// one pixel wide ramp is the soft edge.
fn coverage(radius: f32, distance: f32) -> f32 {
    (radius + 0.5 - distance).clamp(0.0, 1.0)
}

/// Lays `colour` over a pixel with the opacity `cover`.
fn paint(pixel: &mut [u8; PIXEL], colour: Rgb, cover: f32) {
    if cover <= 0.0 {
        return;
    }
    let below = f32::from(pixel[3]) / 255.0 * (1.0 - cover);
    let alpha = cover + below;
    for (channel, new) in pixel.iter_mut().zip(colour) {
        *channel = ((f32::from(new) * cover + f32::from(*channel) * below) / alpha).round() as u8;
    }
    pixel[3] = (alpha * 255.0).round() as u8;
}
