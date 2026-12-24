#version 300 es
precision mediump float;
precision highp int;

layout(std140) uniform Uniforms_std430
{
    highp vec4 toClip;
    highp vec4 map;
    highp vec4 encode;
} uniforms;

uniform highp sampler2D kz_texture0;

in highp vec2 kz_v0;
layout(location = 0) out highp vec4 entryPointParam_fs;

highp vec2 unturn(highp vec2 q, int turns)
{
    highp vec2 s;
    if (turns == 1)
    {
        s = vec2(q.y, 1.0 - q.x);
    }
    else
    {
        if (turns == 2)
        {
            s = vec2(1.0 - q.x, 1.0 - q.y);
        }
        else
        {
            if (turns == 3)
            {
                s = vec2(1.0 - q.y, q.x);
            }
            else
            {
                s = q;
            }
        }
    }
    return s;
}

highp float srgbDecode(highp float e)
{
    highp float _139 = abs(e);
    highp float v;
    if (_139 <= 0.040449999272823333740234375)
    {
        v = _139 / 12.9200000762939453125;
    }
    else
    {
        v = pow((_139 + 0.054999999701976776123046875) / 1.05499994754791259765625, 2.400000095367431640625);
    }
    if (e < 0.0)
    {
        v = -v;
    }
    return v;
}

highp vec3 saturate(highp vec3 x)
{
    return clamp(x, vec3(0.0), vec3(1.0));
}

highp float srgbEncode(highp float v)
{
    highp float _203 = abs(v);
    highp float e;
    if (_203 <= 0.003130800090730190277099609375)
    {
        e = _203 * 12.9200000762939453125;
    }
    else
    {
        e = (1.05499994754791259765625 * pow(_203, 0.4166666567325592041015625)) - 0.054999999701976776123046875;
    }
    if (v < 0.0)
    {
        e = -e;
    }
    return e;
}

highp float nitsToPq(highp float nits)
{
    highp float _287 = pow(clamp(nits / 10000.0, 0.0, 1.0), 0.1593017578125);
    return pow((0.8359375 + (18.8515625 * _287)) / (1.0 + (18.6875 * _287)), 78.84375);
}

void main()
{
    highp vec4 _102 = textureLod(kz_texture0, uniforms.map.xy + (unturn(kz_v0, int(uniforms.encode.z) & 3) * uniforms.map.zw), 0.0);
    int encoding = int(uniforms.encode.x);
    if (encoding == 3)
    {
        entryPointParam_fs = _102;
        return;
    }
    if (encoding == 4)
    {
        highp float a;
        if (_102.w > 0.0)
        {
            a = _102.w;
        }
        else
        {
            a = 1.0;
        }
        highp vec3 c = _102.xyz / vec3(a);
        highp vec3 l = vec3(srgbDecode(c.x), srgbDecode(c.y), srgbDecode(c.z));
        highp vec3 p3 = saturate(vec3(dot(vec3(0.822462022304534912109375, 0.17753799259662628173828125, 0.0), l), dot(vec3(0.03319419920444488525390625, 0.96680581569671630859375, 0.0), l), dot(vec3(0.01708259992301464080810546875, 0.072397403419017791748046875, 0.910520017147064208984375), l)));
        entryPointParam_fs = vec4(vec3(srgbEncode(p3.x), srgbEncode(p3.y), srgbEncode(p3.z)) * a, _102.w);
        return;
    }
    highp vec3 light = vec3(srgbDecode(_102.x), srgbDecode(_102.y), srgbDecode(_102.z));
    if (encoding == 0)
    {
        entryPointParam_fs = vec4(light * (uniforms.encode.y / 80.0), _102.w);
        return;
    }
    else
    {
        if (encoding == 1)
        {
            entryPointParam_fs = vec4(light, _102.w);
            return;
        }
    }
    highp vec3 nits = max(vec3(dot(vec3(0.627403914928436279296875, 0.3292829990386962890625, 0.04331310093402862548828125), light), dot(vec3(0.069097302854061126708984375, 0.9195404052734375, 0.011362300254404544830322265625), light), dot(vec3(0.0163914002478122711181640625, 0.088013298809528350830078125, 0.8955953121185302734375), light)), vec3(0.0)) * uniforms.encode.y;
    entryPointParam_fs = vec4(nitsToPq(nits.x), nitsToPq(nits.y), nitsToPq(nits.z), _102.w);
}

