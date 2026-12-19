struct Camera { eye: vec4f, heading: vec4f, hud: vec4f }
@group(0) @binding(0) var<uniform> cam: Camera;

struct WorldVertex {
    @builtin(position) p: vec4f,
    @location(0) world: vec3f,
    @location(1) color: vec3f,
    @location(2) depth: f32,
}
@vertex fn terrain_vs(@location(0) point: vec3f, @location(1) color: vec3f) -> WorldVertex {
    let f = normalize(cam.heading.xyz);
    let r = normalize(cross(vec3f(0, 1, 0), f));
    let u = cross(f, r);
    let d = point - cam.eye.xyz;
    let z = dot(f, d);
    return WorldVertex(vec4f(dot(r,d)*1.65*cam.hud.y/cam.hud.x, dot(u,d)*1.65,
        (z-0.045)*1.0003, z), point, color, z);
}
@fragment fn terrain_fs(v: WorldVertex) -> @location(0) vec4f {
    let grid = floor(v.world * 13.0);
    let grain = fract(dot(grid, vec3f(0.3819, 0.7451, 0.1564)));
    let bands = 0.95 + 0.05 * step(0.25,fract(v.world.y*5.0));
    let fog = smoothstep(26.0, 105.0, v.depth);
    let color = v.color * bands * (0.87 + 0.16 * grain);
    return vec4f(mix(color, vec3f(0.52, 0.72, 0.73), fog * 0.87), 1);
}

struct HudVertex {
    @builtin(position) p: vec4f,
    @location(0) color: vec4f,
}
@vertex fn hud_vs(@builtin(vertex_index) v:u32, @builtin(instance_index) i:u32) -> HudVertex {
    var size = vec2f(14, 2);
    var center = vec2f(0);
    var color = vec4f(0.98,0.92,0.80,0.90);
    if i == 1u { size = size.yx; }
    if i >= 2u {
        let index = (i-2u)%5u;
        center = vec2f((f32(index)-2.0)*42.0, -cam.hud.y/2.0+34.0);
        if i < 7u {
            size = vec2f(38);
            color = select(vec4f(0.02,0.025,0.03,0.85), vec4f(1,0.89,0.69,1),
                index == u32(cam.hud.z));
        } else {
            size = vec2f(30);
            color = array<vec4f,5>(vec4f(0.68,0.31,0.12,1),vec4f(0.73,0.48,0.30,1),
                vec4f(0.85,0.80,0.64,1),vec4f(0.42,0.27,0.14,1),vec4f(0.13,0.55,0.56,1))[index];
        }
    }
    let quad = array<vec2f,6>(vec2f(-.5,-.5),vec2f(.5,-.5),vec2f(.5,.5),
        vec2f(-.5,-.5),vec2f(.5,.5),vec2f(-.5,.5));
    return HudVertex(vec4f((center+quad[v]*size)*2.0/cam.hud.xy,0,1),color);
}
@fragment fn hud_fs(h:HudVertex) -> @location(0) vec4f { return h.color; }
