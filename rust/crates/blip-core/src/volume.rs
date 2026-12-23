//! How loud Blip is: one curve for its own sounds and the games'.

/// 0..100 -> 0..0.4, on a curve that sounds even to the ear.
pub fn amplitude(volume: f64) -> f32 {
    let v = (volume.clamp(0.0, 100.0) / 100.0) as f32;
    0.4 * v * v
}
