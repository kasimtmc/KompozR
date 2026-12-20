#version 300 es

struct Varyings
{
    vec4 position;
    vec2 q;
};

const vec2 _23[6] = vec2[](vec2(0.0), vec2(1.0, 0.0), vec2(1.0), vec2(0.0), vec2(1.0), vec2(0.0, 1.0));

layout(std140) uniform Uniforms_std430
{
    vec4 toClip;
    vec4 map;
    vec4 rowR;
    vec4 rowG;
    vec4 rowB;
    vec4 chroma;
    vec4 tone;
    vec4 extra;
} uniforms;

layout(location = 0) in vec4 instance_rect;
out vec2 kz_v0;

void main()
{
    uint _21 = uint(gl_VertexID) % 6u;
    Varyings _out;
    _out.position = vec4((mix(instance_rect.xy, instance_rect.zw, _23[_21]) * uniforms.toClip.xy) + uniforms.toClip.zw, 0.0, 1.0);
    _out.q = _23[_21];
    gl_Position = _out.position;
    kz_v0 = _out.q;
}

