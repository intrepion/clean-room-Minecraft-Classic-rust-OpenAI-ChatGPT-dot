#include <metal_stdlib>
using namespace metal;

struct TerrainVertex { packed_float3 point; packed_float3 color; };
struct Camera { float4 eye_aspect; float4 heading; };
struct TerrainPixel {
    float4 position [[position]];
    float3 color;
    float3 world;
    float depth;
};

vertex TerrainPixel island_vertex(uint index [[vertex_id]],
                                  const device TerrainVertex *mesh [[buffer(0)]],
                                  constant Camera &camera [[buffer(1)]]) {
    float3 forward = normalize(camera.heading.xyz);
    float3 right = normalize(cross(float3(0, 1, 0), forward));
    float3 up = cross(forward, right);
    float3 point = float3(mesh[index].point);
    float3 delta = point - camera.eye_aspect.xyz;
    float z = dot(forward, delta);
    return {
        float4(dot(right, delta) * 1.65 * camera.eye_aspect.w, dot(up, delta) * 1.65,
               (z - 0.045) * 1.0003, z),
        float3(mesh[index].color), point, z
    };
}

fragment float4 island_fragment(TerrainPixel in [[stage_in]]) {
    float grain = fract(dot(floor(in.world * 13.0), float3(0.3819, 0.7451, 0.1564)));
    float bands = 0.95 + 0.05 * step(0.25, fract(in.world.y * 5.0));
    float fog = smoothstep(26.0, 105.0, in.depth) * 0.87;
    return float4(mix(in.color * bands * (0.87 + 0.16 * grain), float3(0.52, 0.72, 0.73), fog), 1);
}
