#version 430 core
struct Fish { vec2 pos; vec2 vel; };
layout(std430, binding = 1) readonly buffer Dst { Fish fish[]; };
uniform vec2 world;
uniform float time;
out vec3 color;

// Body (two triangles) and tail (one), pointing along +x.
const vec2 SHAPE[9] = vec2[](
    vec2(1.0, 0.0), vec2(0.15, 0.34), vec2(-0.55, 0.0),
    vec2(1.0, 0.0), vec2(-0.55, 0.0), vec2(0.15, -0.34),
    vec2(-0.45, 0.0), vec2(-1.0, 0.36), vec2(-1.0, -0.36));

void main() {
    Fish f = fish[gl_InstanceID];
    vec2 dir = normalize(f.vel);
    vec2 s = SHAPE[gl_VertexID];
    // Wag the tail, out of phase per fish.
    if (s.x < -0.9) s.y += 0.22 * sin(time * 14.0 + float(gl_InstanceID) * 1.7);
    vec2 p = f.pos + mat2(dir, vec2(-dir.y, dir.x)) * s * 0.016;
    gl_Position = vec4(p / world, 0.0, 1.0);
    float t = clamp((length(f.vel) - 0.22) / 0.5, 0.0, 1.0);
    color = mix(vec3(0.45, 0.72, 0.85), vec3(0.95, 0.97, 1.0), t);
}
