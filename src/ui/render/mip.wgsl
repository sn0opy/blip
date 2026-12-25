// Averages in linear light so stars keep their brightness when the view is zoomed out.

@group(0) @binding(0) var larger: texture_2d<f32>;
@group(0) @binding(1) var smaller: texture_storage_2d<rgba8unorm, write>;

fn to_linear(v: vec3<f32>) -> vec3<f32> {
    return select(pow((v + 0.055) / 1.055, vec3(2.4)), v / 12.92, v <= vec3(0.04045));
}

fn to_srgb(v: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(v, vec3(1.0 / 2.4)) - 0.055, v * 12.92, v <= vec3(0.0031308));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(smaller);
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    let last = textureDimensions(larger) - 1u;
    var sum = vec3(0.0);
    for (var i = 0u; i < 4u; i++) {
        let at = min(2u * id.xy + vec2(i % 2u, i / 2u), last);
        sum += to_linear(textureLoad(larger, at, 0).rgb);
    }
    textureStore(smaller, id.xy, vec4(to_srgb(sum / 4.0), 1.0));
}
