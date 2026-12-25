struct Camera {
    view: mat4x4<f32>,
    rotation: mat4x4<f32>,
    // Where it is once the model is turned; infinitely far away if w is 0.
    eye: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) relief: f32,
    @location(2) color: vec4<f32>,
    @location(3) place: vec3<f32>,
    @location(4) viewer: vec3<f32>,
};

@vertex
fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) relief: f32,
    @location(3) placement: vec4<f32>,
    // A model where alpha is 0, a flat disc of this colour where it is 1.
    @location(4) color: vec4<f32>,
) -> Out {
    var local = position * placement.w;
    if color.a > 0.5 {
        // Always facing the viewer: times the transposed, which is the inverse rotation.
        local = (vec4<f32>(local, 0.0) * camera.rotation).xyz;
    }
    var out: Out;
    out.position = camera.view * vec4<f32>(local + placement.xyz, 1.0);
    out.normal = (camera.rotation * vec4<f32>(normal, 0.0)).xyz;
    out.place = (camera.rotation * vec4<f32>(local + placement.xyz, 0.0)).xyz;
    out.viewer = camera.eye.xyz - camera.eye.w * out.place;
    out.relief = relief;
    out.color = color;
    return out;
}

@fragment
fn fs_main(in: Out) -> @location(0) vec4<f32> {
    if in.color.a > 0.5 {
        return vec4<f32>(in.color.rgb, 1.0);
    }
    // Scans are often not closed: the side that is seen is lit, whichever it is. At the edge of
    // the model the smooth normal alone cannot tell; the triangle has to agree.
    var n = normalize(in.normal);
    let face = cross(dpdx(in.place), dpdy(in.place));
    if dot(n, in.viewer) < 0.0 && dot(n, face) * dot(face, in.viewer) < 0.0 {
        n = -n;
    }
    // Whitened like the photographs, with the light from the upper left.
    let key = max(dot(n, vec3<f32>(-0.52, 0.58, 0.63)), 0.0);
    let fill = max(dot(n, vec3<f32>(0.60, -0.35, 0.72)), 0.0);
    let v = (0.05 + 0.86 * key + 0.20 * fill) * in.relief * vec3<f32>(1.0, 0.985, 0.955);
    return vec4<f32>(pow(v / (1.0 + 0.25 * v), vec3<f32>(1.0 / 2.2)), 1.0);
}

@fragment
fn fs_ghost(in: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color.rgb, 0.3);
}
