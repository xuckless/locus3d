// Draws nothing of its own: what is there is multiplied by the blending (`upscale.rs`).

@fragment
fn fragment() -> @location(0) vec4<f32> {
    return vec4(0.0);
}
