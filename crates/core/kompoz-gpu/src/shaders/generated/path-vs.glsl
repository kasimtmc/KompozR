#version 300 es

struct Varyings
{
    vec4 position;
    vec4 edge;
    float aliased;
    vec2 offset;
};

const vec2 _25[6] = vec2[](vec2(0.0), vec2(1.0, 0.0), vec2(1.0), vec2(0.0), vec2(1.0), vec2(0.0, 1.0));

layout(std140) uniform Uniforms_std430
{
    vec4 toClip;
} uniforms;

layout(location = 2) in vec4 instance_mode;
layout(location = 0) in vec4 instance_edge;
layout(location = 1) in vec4 instance_region;
flat out vec4 kz_v0;
flat out float kz_v1;
flat out vec2 kz_v2;

void main()
{
    float _52 = floor(min(instance_edge.x, instance_edge.z)) + instance_mode.yz.x;
    float _58 = floor(min(instance_edge.y, instance_edge.w)) + instance_mode.yz.y;
    vec4 quad = vec4(_52, _58, instance_region.z, ceil(max(instance_edge.y, instance_edge.w)) + instance_mode.yz.y);
    vec4 _68 = quad;
    vec4 _72 = vec4(max(vec2(_52, _58), instance_region.xy), min(_68.zw, instance_region.zw));
    quad = _72;
    vec2 _76 = max(_72.zw, _72.xy);
    quad.z = _76.x;
    quad.w = _76.y;
    Varyings _out;
    _out.position = vec4((mix(quad.xy, quad.zw, _25[uint(gl_VertexID) % 6u]) * uniforms.toClip.xy) + uniforms.toClip.zw, 0.0, 1.0);
    _out.edge = instance_edge;
    _out.offset = instance_mode.yz;
    _out.aliased = instance_mode.x;
    gl_Position = _out.position;
    kz_v0 = _out.edge;
    kz_v1 = _out.aliased;
    kz_v2 = _out.offset;
}

