#version 300 es
layout(location = 0) in vec3 position;
layout(location = 1) in vec3 material;
uniform vec3 eye;
uniform vec3 direction;
uniform float inverseAspect;
out vec3 color;
out vec3 world;
out float depth;

void main() {
    vec3 facing = normalize(direction);
    vec3 right = normalize(cross(vec3(0.0, 1.0, 0.0), facing));
    vec3 up = cross(facing, right);
    vec3 delta = position - eye;
    float z = dot(facing, delta);
    gl_Position = vec4(dot(right, delta) * 1.65 * inverseAspect,
                       dot(up, delta) * 1.65, z * 1.001 - 0.09, z);
    color = material;
    world = position;
    depth = z;
}
