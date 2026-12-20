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

const vec2 _86[6] = vec2[](vec2(0.0), vec2(1.0, 0.0), vec2(1.0), vec2(0.0), vec2(1.0), vec2(0.0, 1.0));

layout(std140) uniform Uniforms_std430
{
    vec4 toClip;
    vec4 texels;
    vec4 blend;
    vec4 origin;
} uniforms;

layout(location = 0) in vec4 instance_bounds;
layout(location = 6) in vec4 instance_xform;
layout(location = 7) in vec4 instance_extra;
layout(location = 11) in vec4 instance_projection;
layout(location = 1) in vec4 instance_shape;
layout(location = 5) in vec4 instance_uv;
layout(location = 2) in vec4 instance_radii;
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
    uint _84 = uint(gl_VertexID) % 6u;
    vec2 _104 = mix(instance_bounds.xy, instance_bounds.zw, _86[_84]);
    mat3 m = mat3(vec3(instance_xform.x, instance_xform.z, instance_extra.x), vec3(instance_xform.y, instance_xform.w, instance_extra.y), vec3(instance_projection.x, instance_projection.y, instance_projection.z));
    vec3 _133 = vec3(_104, 1.0) * m;
    float _134 = _133.z;
    vec3 placed;
    vec2 local;
    if (_134 > 0.0)
    {
        vec2 snapped = round((_133.xy / vec2(_134)) * 16.0) / vec2(16.0);
        vec3 _145 = m[1];
        vec3 _146 = m[2];
        vec3 _150 = m[0];
        vec3 back = ((cross(_145, _146) * snapped.x) + (cross(_146, _150) * snapped.y)) + cross(_150, _145);
        float _157 = back.z;
        if (abs(_157) > 9.9999996826552253889678874634872e-21)
        {
            vec2 local_1 = back.xy / vec2(_157);
            placed = vec3(local_1, 1.0) * m;
            local = local_1;
        }
        else
        {
            placed = _133;
            local = _104;
        }
    }
    else
    {
        placed = _133;
        local = _104;
    }
    Varyings _out;
    _out.position = vec4(((placed.xy - (uniforms.origin.xy * placed.z)) * uniforms.toClip.xy) + (uniforms.toClip.zw * placed.z), 0.0, placed.z);
    _out.local = local;
    _out.w = placed.z;
    _out.move = vec2(m[0].z, m[1].z);
    int kind = int(instance_extra.z + 0.5);
    bool _flat;
    if (kind == 5)
    {
        _flat = true;
    }
    else
    {
        _flat = kind == 6;
    }
    vec2 across;
    if (_flat)
    {
        across = (local - instance_shape.xy) / (instance_shape.zw - instance_shape.xy);
    }
    else
    {
        across = _86[_84];
    }
    _out.texcoord = mix(instance_uv.xy, instance_uv.zw, across);
    _out.vertexColor = vec4(0.0);
    _out.shape = instance_shape;
    _out.radii = instance_radii;
    _out.color = instance_color;
    _out.params = instance_params;
    _out.uv = instance_uv;
    _out.kindFlags = instance_extra.zw;
    _out.paint = instance_paint;
    _out.gradient = instance_gradient;
    _out._filter = instance_filter;
    float det = (instance_xform.x * instance_xform.w) - (instance_xform.z * instance_xform.y);
    if (instance_projection.x == 0.0)
    {
        _flat = instance_projection.y == 0.0;
    }
    else
    {
        _flat = false;
    }
    if (_flat)
    {
        _flat = abs(det) > 9.9999996826552253889678874634872e-21;
    }
    else
    {
        _flat = false;
    }
    vec4 a;
    if (_flat)
    {
        a = vec4(instance_xform.w, -instance_xform.y, -instance_xform.z, instance_xform.x) / vec4(det);
    }
    else
    {
        a = vec4(0.0);
    }
    _out.steps = a;
    if (_flat)
    {
        _flat = instance_filter.x == 0.0;
    }
    else
    {
        _flat = false;
    }
    bool plain;
    if (_flat)
    {
        plain = instance_filter.z == 0.0;
    }
    else
    {
        plain = false;
    }
    bool solid;
    if (kind == 0)
    {
        solid = int(instance_paint.x + 0.5) == 0;
    }
    else
    {
        solid = false;
    }
    bool texels;
    if (kind == 7)
    {
        texels = (int(instance_extra.w + 0.5) & 9) == 0;
    }
    else
    {
        texels = false;
    }
    _out.inside = vec4(2.0);
    if (plain)
    {
        if (solid)
        {
            _flat = true;
        }
        else
        {
            _flat = texels;
        }
    }
    else
    {
        _flat = false;
    }
    if (_flat)
    {
        vec4 s = _out.steps;
        vec2 reach = vec2(abs(s.x) + abs(s.z), abs(s.y) + abs(s.w)) * 0.5;
        float _438 = max(max(instance_radii.x, instance_radii.y), max(instance_radii.z, instance_radii.w));
        float _440 = reach.x;
        float _442 = reach.y;
        vec2 inA = vec2(max(_440, _438), _442);
        vec2 inB = vec2(_440, max(_442, _438));
        vec4 a_1 = vec4(instance_shape.xy + inA, instance_shape.zw - inA);
        vec4 b_1 = vec4(instance_shape.xy + inB, instance_shape.zw - inB);
        vec4 b;
        if (texels)
        {
            vec4 within = vec4(instance_params.xy + vec2(0.5), instance_params.zw - vec2(0.5));
            vec2 _466 = within.xy;
            vec2 _469 = within.zw;
            _out.texcoord = (local - instance_params.xy) * instance_uv.zw;
            a = vec4(max(a_1.xy, _466), min(a_1.zw, _469));
            b = vec4(max(b_1.xy, _466), min(b_1.zw, _469));
        }
        else
        {
            a = a_1;
            b = b_1;
        }
        if (all(greaterThan(a.zw, a.xy)))
        {
            vec2 _505 = (local - ((a.xy + a.zw) * 0.5)) / ((a.zw - a.xy) * 0.5);
            _out.inside.x = _505.x;
            _out.inside.y = _505.y;
        }
        if (all(greaterThan(b.zw, b.xy)))
        {
            vec2 _525 = (local - ((b.xy + b.zw) * 0.5)) / ((b.zw - b.xy) * 0.5);
            _out.inside.z = _525.x;
            _out.inside.w = _525.y;
        }
    }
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

