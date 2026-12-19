#version 300 es
precision highp float;
in vec3 color;
in vec3 world;
in float depth;
out vec4 pixel;

void main() {
    float grain = fract(dot(floor(world * 13.0), vec3(0.3819, 0.7451, 0.1564)));
    float band = 0.95 + 0.05 * step(0.25, fract(world.y * 5.0));
    float fog = smoothstep(26.0, 105.0, depth) * 0.87;
    pixel = vec4(mix(color * band * (0.87 + 0.16 * grain),
                     vec3(0.52, 0.72, 0.73), fog), 1.0);
}
