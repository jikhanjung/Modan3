struct Camera { view: mat4x4<f32>, rotation: mat4x4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
};

@vertex
fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) placement: vec4<f32>,
    @location(3) color: vec4<f32>,
) -> Out {
    var out: Out;
    out.position = camera.view * vec4<f32>(position * placement.w + placement.xyz, 1.0);
    out.normal = (camera.rotation * vec4<f32>(normal, 0.0)).xyz;
    out.color = color.rgb;
    return out;
}

@fragment
fn fs_main(in: Out) -> @location(0) vec4<f32> {
    // Lit from the viewer; both sides, because scans are often not closed.
    let light = abs(dot(normalize(in.normal), normalize(vec3<f32>(0.3, 0.4, 1.0))));
    return vec4<f32>(in.color * (0.25 + 0.75 * light), 1.0);
}
