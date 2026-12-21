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
    @location(1) panel: vec2f,
    @location(2) @interpolate(flat) kind: u32,
}
@vertex fn hud_vs(@builtin(vertex_index) v:u32, @builtin(instance_index) i:u32) -> HudVertex {
    var size = vec2f(14, 2);
    var center = vec2f(0);
    var color = vec4f(0.98,0.92,0.80,0.90);
    if i == 1u { size = size.yx; }
    if i >= 2u {
        let index = (i-2u)%5u;
        // 206 pixels across at full size, with eight pixels of margin per side.
        let palette_scale = min(1.0, cam.hud.x / 222.0);
        center = vec2f((f32(index)-2.0)*42.0*palette_scale, -cam.hud.y/2.0+34.0);
        if i < 7u {
            size = vec2f(38.0 * palette_scale);
            color = select(vec4f(0.02,0.025,0.03,0.85), vec4f(1,0.89,0.69,1),
                index == u32(cam.hud.z));
        } else {
            size = vec2f(30.0 * palette_scale);
            color = array<vec4f,5>(vec4f(0.68,0.31,0.12,1),vec4f(0.73,0.48,0.30,1),
                vec4f(0.85,0.80,0.64,1),vec4f(0.42,0.27,0.14,1),vec4f(0.13,0.55,0.56,1))[index];
        }
    }
    let quad = array<vec2f,6>(vec2f(-.5,-.5),vec2f(.5,-.5),vec2f(.5,.5),
        vec2f(-.5,-.5),vec2f(.5,.5),vec2f(-.5,.5));
    if i == 13u {
        let close_failed = cam.hud.w >= 4.0;
        let extra = select(0.0, 14.0, close_failed);
        let panel = quad[v] * vec2f(152, 24.0 + extra) - vec2f(0, extra/2.0);
        let scale = min(1.0, min(cam.hud.x / 168.0, cam.hud.y / 84.0));
        let top = vec2f(0, cam.hud.y/2.0 - 29.0*scale);
        return HudVertex(vec4f((top + panel*scale)*2.0/cam.hud.xy,0,1),
            vec4f(0.04, 0.07, 0.07, 0.97), panel, select(2u,1u,close_failed));
    }
    if i == 12u {
        if cam.heading.w > 0.5 {
            let ring = quad[v] * vec2f(26);
            return HudVertex(vec4f(ring * 2.0 / cam.hud.xy, 0, 1),
                vec4f(0.99,0.76,0.32,1), ring, 3u);
        }
        // The same HUD quad carries sensitivity, backup state, and controller hint.
        let extra = select(0.0, 20.0, cam.eye.w >= 3.0);
        let panel = quad[v] * vec2f(288, 110.0 + extra) - vec2f(0, extra/2.0);
        let ratio = min(1.0, min(cam.hud.x / 306.0, cam.hud.y / (130.0 + 2.0*extra)));
        let kind = 4u + 2u * u32(cam.eye.w) + u32(cam.hud.w) % 2u;
        return HudVertex(vec4f(panel * ratio * 2.0 / cam.hud.xy, 0, 1), vec4f(0.04, 0.07, 0.07, 0.97), panel, kind);
    }
    return HudVertex(vec4f((center+quad[v]*size)*2.0/cam.hud.xy,0,1),color,vec2f(0),0u);
}
// Original 5x5 lettering, packed top-left to bottom-right.
fn letter(pixel: vec2i, glyph: u32) -> bool {
    if any(pixel < vec2i(0)) || any(pixel >= vec2i(5)) { return false; }
    let masks = array<u32,26>(0x0000000u, 0x0e8fe31u, 0x1e8c63eu, 0x1f87a1fu, 0x108421fu, 0x11cd671u, 0x0e8c62eu, 0x1e8fa10u, 0x1e8fa51u, 0x0f8383eu, 0x1f21084u, 0x118c62eu, 0x1151084u, 0x1f87a10u, 0x0c87a2eu, 0x11dd631u, 0x11cd671u, 0x0e8c62eu, 0x108421fu, 0x118d771u, 0x1e8fa3eu, 0xf8420fu, 0x12a6292u, 0x118c544u, 0x1f08884u, 0x0e8ba2eu);
    return ((masks[glyph] >> (24u-u32(pixel.x+5*pixel.y))) & 1u) != 0u;
}

@fragment fn hud_fs(h:HudVertex) -> @location(0) vec4f {
    if h.kind == 0u { return h.color; }
    if h.kind == 1u || h.kind == 2u {
        let row = vec2i(floor((vec2f(h.panel.x, -h.panel.y)+vec2f(66,5))/2.0));
        if row.x >= 0 && row.x < 66 {
            let label = array<u32,11>(9u,1u,23u,3u,0u,13u,1u,12u,18u,3u,2u);
            if letter(vec2i(row.x%6,row.y),label[u32(row.x/6)]) {
                return vec4f(1,0.70,0.52,1);
            }
        }
        if h.kind == 1u {
            let hint = row - vec2i(0,7);
            if hint.x >= 0 && hint.x < 66 {
                let label = array<u32,11>(13u,25u,0u,2u,12u,9u,21u,1u,8u,2u,0u);
                if letter(vec2i(hint.x%6,hint.y),label[u32(hint.x/6)]) {
                    return vec4f(0.93,0.91,0.81,1);
                }
            }
        }
        return h.color;
    }
    if h.kind == 3u {
        let radius_squared = dot(h.panel, h.panel);
        if radius_squared < 64.0 || radius_squared > 144.0 { discard; }
        if radius_squared < 81.0 || radius_squared > 121.0 {
            return vec4f(0.035,0.025,0.018,1);
        }
        return h.color;
    }
    let top = vec2i(floor((vec2f(h.panel.x, -h.panel.y)+vec2f(72,33))/4.0));
    let pad = (h.kind - 4u) % 2u == 1u;
    let backup = (h.kind - 4u) / 6u;
    let bottom = vec2i(floor((vec2f(h.panel.x, -h.panel.y)+vec2f(select(78.0,84.0,pad),-9.0))/2.0));
    if top.x >= 0 && top.x < 36 {
        let heading = array<u32,6>(7u, 1u, 11u, 9u, 3u, 2u);
        if letter(vec2i(top.x%6,top.y),heading[u32(top.x/6)]) { return vec4f(1,0.83,0.58,1); }
    }
    if bottom.x >= 0 && bottom.x < select(78,84,pad) {
        let keyboard = array<u32,14>(3u,5u,10u,3u,8u,0u,10u,6u,0u,7u,4u,1u,12u,0u);
        let controller = array<u32,14>(3u,5u,10u,3u,8u,0u,6u,8u,0u,9u,10u,1u,8u,10u);
        let index = u32(bottom.x/6);
        if letter(vec2i(bottom.x%6,bottom.y),select(keyboard[index],controller[index],pad)) {
            return vec4f(0.93,0.91,0.81,1);
        }
    }
    let speed = vec2i(floor((vec2f(h.panel.x, -h.panel.y)+vec2f(90,-30))/2.0));
    if speed.x >= 0 && speed.x < 90 {
        let prefix = array<u32,9>(13u,14u,0u,15u,17u,11u,9u,3u,0u);
        let names = array<u32,18>(
            9u,18u,17u,19u,0u,0u,
            16u,17u,8u,15u,1u,18u,
            13u,1u,9u,10u,0u,0u);
        let index = u32(speed.x/6);
        var glyph = 0u;
        if index < 9u {
            glyph = prefix[index];
        } else {
            glyph = names[6u*(((h.kind-4u)/2u)%3u)+index-9u];
        }
        if letter(vec2i(speed.x%6,speed.y),glyph) { return vec4f(0.93,0.91,0.81,1); }
    }
    if backup > 0u {
        let row = vec2i(floor((vec2f(h.panel.x, -h.panel.y)+vec2f(78,-52))/2.0));
        if row.x >= 0 && row.x < 78 {
            let labels = array<u32,39>(
                13u,24u,0u,20u,1u,21u,22u,11u,7u,0u,0u,0u,0u,
                20u,1u,21u,22u,11u,7u,0u,9u,1u,23u,3u,2u,0u,
                20u,1u,21u,22u,11u,7u,0u,13u,1u,12u,18u,3u,2u);
            let glyph = labels[(backup-1u)*13u + u32(row.x/6)];
            if letter(vec2i(row.x%6,row.y),glyph) {
                return select(vec4f(0.93,0.91,0.81,1),vec4f(1,0.70,0.52,1),backup == 3u);
            }
        }
    }
    let base = select(-53.0,-73.0,backup > 0u);
    if abs(h.panel.x) > 142 || h.panel.y > 53 || h.panel.y < base { return vec4f(0.65,0.38,0.18,1); }
    return h.color;
}
