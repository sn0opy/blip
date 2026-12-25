// Has to give the same pixels as blip-core's `process::render_preview`.

struct Params {
    src_width: u32,
    src_height: u32,
    width: u32,
    height: u32,
    bin: u32,
    planes: u32,
    bayer: u32,
    cell: vec4<u32>,
}

@group(0) @binding(0) var<uniform> params: Params;
// Two u16 samples per element.
@group(0) @binding(1) var<storage, read> samples: array<u32>;
@group(0) @binding(2) var<storage, read> stretch: array<u32>;
@group(0) @binding(3) var preview: texture_storage_2d<rgba8unorm, write>;

fn sample(plane: u32, x: u32, y: u32) -> u32 {
    let i = (plane * params.src_height + y) * params.src_width + x;
    return (samples[i / 2u] >> (16u * (i % 2u))) & 0xffffu;
}

fn channel(x: u32, y: u32) -> u32 {
    return params.cell[(y % 2u) * 2u + x % 2u];
}

// Direct3D's compiler can't assign to `v[i]` in a loop.
fn only(channel: u32) -> vec3<u32> {
    return select(vec3(0u), vec3(1u), vec3(0u, 1u, 2u) == vec3(channel));
}

fn binned(at: vec2<u32>) -> vec3<u32> {
    let origin = at * params.bin;
    var sum = vec3(0u);
    for (var y = origin.y; y < origin.y + params.bin; y++) {
        for (var x = origin.x; x < origin.x + params.bin; x++) {
            if params.bayer != 0u {
                sum += only(channel(x, y)) * sample(0u, x, y);
            } else {
                for (var p = 0u; p < params.planes; p++) {
                    sum += only(p) * sample(p, x, y);
                }
            }
        }
    }
    let area = params.bin * params.bin;
    if params.bayer != 0u {
        return sum / vec3(area / 4u, area / 2u, area / 4u);
    }
    if params.planes == 1u {
        return vec3(sum.r / area);
    }
    return sum / area;
}

fn debayered(at: vec2<u32>) -> vec3<u32> {
    var sum = vec3(0u);
    var count = vec3(0u);
    let first = max(at, vec2(1u)) - 1u;
    let last = min(at + 1u, vec2(params.src_width, params.src_height) - 1u);
    for (var y = first.y; y <= last.y; y++) {
        for (var x = first.x; x <= last.x; x++) {
            let c = only(channel(x, y));
            sum += c * sample(0u, x, y);
            count += c;
        }
    }
    let center = sample(0u, at.x, at.y);
    let known = only(channel(at.x, at.y)) == vec3(1u);
    return select(sum / max(count, vec3(1u)), vec3(center), known | (count == vec3(0u)));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = id.xy;
    if at.x >= params.width || at.y >= params.height {
        return;
    }
    var color: vec3<u32>;
    if params.bayer != 0u && params.bin == 1u {
        color = debayered(at);
    } else {
        color = binned(at);
    }
    let screen = vec3(
        stretch[color.r] & 0xffu,
        (stretch[color.g] >> 8u) & 0xffu,
        (stretch[color.b] >> 16u) & 0xffu,
    );
    textureStore(preview, at, vec4(vec3<f32>(screen) / 255.0, 1.0));
}
