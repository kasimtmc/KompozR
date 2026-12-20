#version 300 es

struct Varyings
{
    vec4 position;
    vec2 local;
    float w;
    vec2 texcoord;
    vec4 vertexColor;
    vec4 shape;
    vec4 radii;
    vec4 color;
    vec4 params;
    vec4 uv;
    vec2 kindFlags;
    vec4 paint;
    vec4 gradient;
    vec4 _filter;
    vec4 steps;
    vec2 move;
    vec4 inside;
};

layout(std140) uniform Uniforms_std430
{
    vec4 toClip;
    vec4 texels;
    vec4 blend;
    vec4 origin;
} uniforms;

layout(location = 0) in vec4 instance_bounds;
layout(location = 1) in vec4 instance_shape;
layout(location = 2) in vec4 instance_radii;
layout(location = 5) in vec4 instance_uv;
layout(location = 6) in vec4 instance_xform;
layout(location = 7) in vec4 instance_extra;
layout(location = 11) in vec4 instance_projection;
layout(location = 3) in vec4 instance_color;
layout(location = 4) in vec4 instance_params;
layout(location = 8) in vec4 instance_paint;
layout(location = 9) in vec4 instance_gradient;
layout(location = 10) in vec4 instance_filter;
out vec2 kz_v0;
out float kz_v1;
out vec2 kz_v2;
out vec4 kz_v3;
flat out vec4 kz_v4;
flat out vec4 kz_v5;
flat out vec4 kz_v6;
flat out vec4 kz_v7;
flat out vec4 kz_v8;
flat out vec2 kz_v9;
flat out vec4 kz_v10;
flat out vec4 kz_v11;
flat out vec4 kz_v12;
flat out vec4 kz_v13;
flat out vec2 kz_v14;
out vec4 kz_v15;

void main()
{
    int i = int(uint(gl_VertexID) % 3u);
    bool _46 = i == 0;
    vec3 placed;
    if (_46)
    {
        placed = instance_bounds.xyz;
    }
    else
    {
        if (i == 1)
        {
            placed = vec3(instance_bounds.w, instance_shape.xy);
        }
        else
        {
            placed = vec3(instance_shape.zw, instance_radii.x);
        }
    }
    vec2 texcoord;
    if (_46)
    {
        texcoord = instance_radii.yz;
    }
    else
    {
        if (i == 1)
        {
            texcoord = vec2(instance_radii.w, instance_uv.x);
        }
        else
        {
            texcoord = instance_uv.yz;
        }
    }
    Varyings _out;
    _out.position = vec4(((placed.xy - (uniforms.origin.xy * placed.z)) * uniforms.toClip.xy) + (uniforms.toClip.zw * placed.z), 0.0, placed.z);
    _out.local = vec2(0.0);
    _out.w = placed.z;
    _out.move = vec2(0.0);
    _out.texcoord = texcoord;
    vec4 _17;
    if (_46)
    {
        _17 = instance_xform;
    }
    else
    {
        if (i == 1)
        {
            _17 = instance_extra;
        }
        else
        {
            _17 = instance_projection;
        }
    }
    _out.vertexColor = _17;
    _out.shape = vec4(0.0);
    _out.radii = vec4(0.0);
    _out.color = instance_color;
    _out.params = instance_params;
    _out.uv = vec4(0.0);
    _out.kindFlags = vec2(10.0, 0.0);
    _out.paint = instance_paint;
    _out.gradient = instance_gradient;
    _out._filter = instance_filter;
    _out.steps = vec4(0.0);
    _out.inside = vec4(2.0);
    gl_Position = _out.position;
    kz_v0 = _out.local;
    kz_v1 = _out.w;
    kz_v2 = _out.texcoord;
    kz_v3 = _out.vertexColor;
    kz_v4 = _out.shape;
    kz_v5 = _out.radii;
    kz_v6 = _out.color;
    kz_v7 = _out.params;
    kz_v8 = _out.uv;
    kz_v9 = _out.kindFlags;
    kz_v10 = _out.paint;
    kz_v11 = _out.gradient;
    kz_v12 = _out._filter;
    kz_v13 = _out.steps;
    kz_v14 = _out.move;
    kz_v15 = _out.inside;
}

