#version 300 es
precision mediump float;
precision highp int;

struct Varyings
{
    highp vec4 position;
    highp vec2 local;
    highp float w;
    highp vec2 texcoord;
    highp vec4 vertexColor;
    highp vec4 shape;
    highp vec4 radii;
    highp vec4 color;
    highp vec4 params;
    highp vec4 uv;
    highp vec2 kindFlags;
    highp vec4 paint;
    highp vec4 gradient;
    highp vec4 _filter;
    highp vec4 steps;
    highp vec2 move;
    highp vec4 inside;
};

#ifndef SPIRV_CROSS_CONSTANT_ID_5
#define SPIRV_CROSS_CONSTANT_ID_5 511
#endif
const int FLAGS = SPIRV_CROSS_CONSTANT_ID_5;
const int _221 = (FLAGS & 32);
const bool _222 = (_221 != 0);
#ifndef SPIRV_CROSS_CONSTANT_ID_0
#define SPIRV_CROSS_CONSTANT_ID_0 2047
#endif
const int KINDS = SPIRV_CROSS_CONSTANT_ID_0;
#ifndef SPIRV_CROSS_CONSTANT_ID_4
#define SPIRV_CROSS_CONSTANT_ID_4 -1
#endif
const int HOW = SPIRV_CROSS_CONSTANT_ID_4;
const bool _415 = (HOW >= 0);
const bool _1326 = (_221 == 0);
#ifndef SPIRV_CROSS_CONSTANT_ID_1
#define SPIRV_CROSS_CONSTANT_ID_1 63
#endif
const int PAINTS = SPIRV_CROSS_CONSTANT_ID_1;
const int _1603 = (PAINTS & (-2));
const bool _1604 = (_1603 == 0);
#ifndef SPIRV_CROSS_CONSTANT_ID_15
#define SPIRV_CROSS_CONSTANT_ID_15 1
#endif
uniform highp int kz_texture0_levels;
#define TEXTURE0_LEVELS kz_texture0_levels
#define _3228 ((uint(TEXTURE0_LEVELS) + 0u))
#define _3230 ((int(_3228) + 0))
#define _3231 ((_3230 - 1))
#ifndef SPIRV_CROSS_CONSTANT_ID_2
#define SPIRV_CROSS_CONSTANT_ID_2 1
#endif
const int CLIPPED = SPIRV_CROSS_CONSTANT_ID_2;
const bool _4046 = (CLIPPED != 0);
#ifndef SPIRV_CROSS_CONSTANT_ID_3
#define SPIRV_CROSS_CONSTANT_ID_3 1
#endif
const int FILTERED = SPIRV_CROSS_CONSTANT_ID_3;
const bool _4228 = (FILTERED != 0);

layout(std140) uniform Uniforms_std430
{
    highp vec4 toClip;
    highp vec4 texels;
    highp vec4 blend;
    highp vec4 origin;
} uniforms;

uniform highp sampler2D kz_texture0;
uniform highp sampler2D kz_texture3;
uniform highp sampler2D kz_texture2;
uniform highp sampler2D kz_texture5;
uniform highp sampler2D kz_texture1;
uniform highp sampler2D kz_texture4;

in highp vec2 kz_v0;
in highp float kz_v1;
in highp vec2 kz_v2;
in highp vec4 kz_v3;
flat in highp vec4 kz_v4;
flat in highp vec4 kz_v5;
flat in highp vec4 kz_v6;
flat in highp vec4 kz_v7;
flat in highp vec4 kz_v8;
flat in highp vec2 kz_v9;
flat in highp vec4 kz_v10;
flat in highp vec4 kz_v11;
flat in highp vec4 kz_v12;
flat in highp vec4 kz_v13;
flat in highp vec2 kz_v14;
in highp vec4 kz_v15;
layout(location = 0) out highp vec4 entryPointParam_fs;

highp vec2 ddx(highp vec2 p)
{
    return dFdx(p);
}

highp float ddx(highp float p)
{
    return dFdx(p);
}

highp vec2 ddy(highp vec2 p)
{
    return dFdy(p);
}

highp float ddy(highp float p)
{
    return dFdy(p);
}

bool drawn(int kind)
{
    return (KINDS & (1 << kind)) != 0;
}

highp float sat(highp vec3 c)
{
    return max(c.x, max(c.y, c.z)) - min(c.x, min(c.y, c.z));
}

highp vec3 setSat(highp vec3 c, highp float s)
{
    highp float _707 = min(c.x, min(c.y, c.z));
    highp float _709 = max(c.x, max(c.y, c.z));
    highp vec3 _699;
    if (_709 > _707)
    {
        _699 = ((c - vec3(_707)) * s) / vec3(_709 - _707);
    }
    else
    {
        _699 = vec3(0.0);
    }
    return _699;
}

highp float lum(highp vec3 c)
{
    return dot(c, vec3(0.300000011920928955078125, 0.589999973773956298828125, 0.10999999940395355224609375));
}

highp vec3 clipColor(highp vec3 c)
{
    highp float l = lum(c);
    highp float _768 = min(c.x, min(c.y, c.z));
    highp float _770 = max(c.x, max(c.y, c.z));
    bool _750;
    if (_768 < 0.0)
    {
        _750 = (l - _768) > 0.0;
    }
    else
    {
        _750 = false;
    }
    highp vec3 _out;
    if (_750)
    {
        _out = vec3(l) + (((c - vec3(l)) * l) / vec3(l - _768));
    }
    else
    {
        _out = c;
    }
    if (_770 > 1.0)
    {
        _750 = (_770 - l) > 0.0;
    }
    else
    {
        _750 = false;
    }
    if (_750)
    {
        _out = vec3(l) + (((_out - vec3(l)) * (1.0 - l)) / vec3(_770 - l));
    }
    return _out;
}

highp vec3 setLum(highp vec3 c, highp float l)
{
    return clipColor(c + vec3(l - lum(c)));
}

highp float hardLight(highp float s, highp float b)
{
    highp float _945;
    if (s <= 0.5)
    {
        _945 = (b * 2.0) * s;
    }
    else
    {
        highp float _957 = (2.0 * s) - 1.0;
        _945 = (b + _957) - (b * _957);
    }
    return _945;
}

highp float separable(int mode, highp float cs, highp float cb)
{
    highp float r;
    if (mode == 6)
    {
        r = cs * cb;
    }
    else
    {
        if (mode == 7)
        {
            r = (cs + cb) - (cs * cb);
        }
        else
        {
            if (mode == 8)
            {
                r = min(cs, cb);
            }
            else
            {
                if (mode == 9)
                {
                    r = max(cs, cb);
                }
                else
                {
                    if (mode == 18)
                    {
                        r = hardLight(cb, cs);
                    }
                    else
                    {
                        if (mode == 19)
                        {
                            if (cb <= 0.0)
                            {
                                r = 0.0;
                            }
                            else
                            {
                                if (cs >= 1.0)
                                {
                                    r = 1.0;
                                }
                                else
                                {
                                    r = min(1.0, cb / (1.0 - cs));
                                }
                            }
                        }
                        else
                        {
                            if (mode == 20)
                            {
                                if (cb >= 1.0)
                                {
                                    r = 1.0;
                                }
                                else
                                {
                                    if (cs <= 0.0)
                                    {
                                        r = 0.0;
                                    }
                                    else
                                    {
                                        r = 1.0 - min(1.0, (1.0 - cb) / cs);
                                    }
                                }
                            }
                            else
                            {
                                if (mode == 21)
                                {
                                    r = hardLight(cs, cb);
                                }
                                else
                                {
                                    if (mode == 22)
                                    {
                                        if (cb <= 0.25)
                                        {
                                            r = ((((16.0 * cb) - 12.0) * cb) + 4.0) * cb;
                                        }
                                        else
                                        {
                                            r = sqrt(cb);
                                        }
                                        if (cs <= 0.5)
                                        {
                                            r = cb - (((1.0 - (2.0 * cs)) * cb) * (1.0 - cb));
                                        }
                                        else
                                        {
                                            r = cb + (((2.0 * cs) - 1.0) * (r - cb));
                                        }
                                    }
                                    else
                                    {
                                        if (mode == 23)
                                        {
                                            r = abs(cs - cb);
                                        }
                                        else
                                        {
                                            if (mode == 24)
                                            {
                                                r = (cs + cb) - ((2.0 * cs) * cb);
                                            }
                                            else
                                            {
                                                r = cs;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    return r;
}

highp vec4 blendColors(highp vec4 s, highp vec4 d, int mode)
{
    highp vec3 cs;
    if (s.w > 0.0)
    {
        cs = s.xyz / vec3(s.w);
    }
    else
    {
        cs = vec3(0.0);
    }
    highp vec3 cb;
    if (d.w > 0.0)
    {
        cb = d.xyz / vec3(d.w);
    }
    else
    {
        cb = vec3(0.0);
    }
    highp float fs;
    highp float fd;
    if (mode == 11)
    {
        fs = 0.0;
        fd = 0.0;
    }
    else
    {
        if (mode == 0)
        {
            fs = 1.0;
            fd = 0.0;
        }
        else
        {
            if (mode == 12)
            {
                fs = 0.0;
                fd = 1.0;
            }
            else
            {
                if (mode == 1)
                {
                    fs = 1.0;
                    fd = 1.0 - s.w;
                }
                else
                {
                    if (mode == 13)
                    {
                        fs = 1.0 - d.w;
                        fd = 1.0;
                    }
                    else
                    {
                        if (mode == 2)
                        {
                            fs = d.w;
                            fd = 0.0;
                        }
                        else
                        {
                            if (mode == 4)
                            {
                                fs = 0.0;
                                fd = s.w;
                            }
                            else
                            {
                                if (mode == 14)
                                {
                                    fs = 1.0 - d.w;
                                    fd = 0.0;
                                }
                                else
                                {
                                    if (mode == 15)
                                    {
                                        fs = 0.0;
                                        fd = 1.0 - s.w;
                                    }
                                    else
                                    {
                                        if (mode == 3)
                                        {
                                            fs = d.w;
                                            fd = 1.0 - s.w;
                                        }
                                        else
                                        {
                                            if (mode == 16)
                                            {
                                                fs = 1.0 - d.w;
                                                fd = s.w;
                                            }
                                            else
                                            {
                                                if (mode == 17)
                                                {
                                                    fs = 1.0 - d.w;
                                                    fd = 1.0 - s.w;
                                                }
                                                else
                                                {
                                                    fs = -1.0;
                                                    fd = 0.0;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    highp vec4 _out;
    if (fs >= 0.0)
    {
        _out = (s * fs) + (d * fd);
    }
    else
    {
        if (mode == 10)
        {
            _out = min(s + d, vec4(1.0));
        }
        else
        {
            if (mode == 5)
            {
                _out = s * d;
            }
            else
            {
                highp vec3 b;
                if (mode == 25)
                {
                    b = setLum(setSat(cs, sat(cb)), lum(cb));
                }
                else
                {
                    if (mode == 26)
                    {
                        b = setLum(setSat(cb, sat(cs)), lum(cb));
                    }
                    else
                    {
                        if (mode == 27)
                        {
                            b = setLum(cs, lum(cb));
                        }
                        else
                        {
                            if (mode == 28)
                            {
                                b = setLum(cb, lum(cs));
                            }
                            else
                            {
                                b = vec3(separable(mode, cs.x, cb.x), separable(mode, cs.y, cb.y), separable(mode, cs.z, cb.z));
                            }
                        }
                    }
                }
                highp float _1101 = s.w * d.w;
                _out = vec4(((s.xyz * (1.0 - d.w)) + (d.xyz * (1.0 - s.w))) + (b * _1101), (s.w + d.w) - _1101);
            }
        }
    }
    return _out;
}

highp vec4 finish(highp vec4 src, highp float cover, highp vec2 pixel)
{
    int how;
    if (_415)
    {
        how = HOW;
    }
    else
    {
        how = int(uniforms.blend.y + 0.5);
    }
    highp vec4 _out;
    if (how == 1)
    {
        _out = mix(vec4(1.0), src, vec4(cover));
    }
    else
    {
        if (how == 2)
        {
            _out = vec4(0.0, 0.0, 0.0, mix(1.0, src.w, cover));
        }
        else
        {
            if (how == 3)
            {
                _out = vec4(0.0, 0.0, 0.0, cover);
            }
            else
            {
                if (how == 4)
                {
                    highp vec4 _460 = textureLod(kz_texture3, pixel * uniforms.blend.zw, 0.0);
                    _out = mix(_460, blendColors(src, _460, int(uniforms.blend.x + 0.5)), vec4(cover));
                }
                else
                {
                    _out = src * cover;
                }
            }
        }
    }
    return _out;
}

bool paints(int paint)
{
    return (PAINTS & (1 << paint)) != 0;
}

highp float tableWidth()
{
    return round(1.0 / uniforms.texels.z);
}

highp vec4 tableLoad(ivec2 _1644)
{
    highp vec4 _1653 = texelFetch(kz_texture2, ivec3(_1644, 0).xy, 0);
    return _1653;
}

highp vec4 tableTexel(highp float x, highp float row)
{
    return tableLoad(ivec2(int(x + 0.5), int(row + 0.5)));
}

highp vec2 saturate(highp vec2 x)
{
    return clamp(x, vec2(0.0), vec2(1.0));
}

highp vec4 paintOne(highp vec2 p, highp vec2 gx, highp vec2 gy, highp vec4 color, highp vec4 paint, highp vec4 g, bool second)
{
    int kind = int(paint.x + 0.5);
    bool found;
    if (kind == 0)
    {
        found = true;
    }
    else
    {
        found = _1604;
    }
    if (found)
    {
        return color;
    }
    int bits = int(paint.y + 0.5);
    highp vec2 _1493;
    highp vec2 _1494;
    highp vec2 _1495;
    if ((bits & 8) != 0)
    {
        highp vec3 h = vec3(p, 1.0);
        highp float last = tableWidth() - 1.0;
        highp vec3 r0 = tableTexel(last - 2.0, paint.w).xyz;
        highp vec3 r1 = tableTexel(last - 1.0, paint.w).xyz;
        highp vec3 r2 = tableTexel(last, paint.w).xyz;
        highp float _1664 = dot(r2, h);
        highp vec2 _1667 = vec2(dot(r0, h), dot(r1, h)) / vec2(_1664);
        highp vec2 _1670 = r2.xy;
        highp vec2 jx = (r0.xy - (_1670 * _1667.x)) / vec2(_1664);
        highp vec2 jy = (r1.xy - (_1670 * _1667.y)) / vec2(_1664);
        _1493 = _1667;
        _1494 = vec2(dot(jx, gx), dot(jy, gx));
        _1495 = vec2(dot(jx, gy), dot(jy, gy));
    }
    else
    {
        _1493 = p;
        _1494 = gx;
        _1495 = gy;
    }
    if (paints(4))
    {
        found = kind == 4;
    }
    else
    {
        found = false;
    }
    highp float a;
    highp float before;
    highp vec4 previous;
    if (found)
    {
        if (second)
        {
            highp vec4 _1711 = textureGrad(kz_texture5, _1493, _1494, _1495);
            previous = _1711;
        }
        else
        {
            highp vec4 _1720 = textureGrad(kz_texture1, _1493, _1494, _1495);
            previous = _1720;
        }
        if ((bits & 48) != 0)
        {
            highp vec2 size;
            if (second)
            {
                uvec2 _vecSize = uvec2(textureSize(kz_texture5, 0));
                size.x = float(_vecSize.x);
                size.y = float(_vecSize.y);
            }
            else
            {
                uvec2 _vecSize_1 = uvec2(textureSize(kz_texture1, 0));
                size.x = float(_vecSize_1.x);
                size.y = float(_vecSize_1.y);
            }
            highp vec2 at = _1493 * size;
            highp vec2 fade = saturate(vec2(1.0) - abs(at - clamp(at, vec2(0.5), size - vec2(0.5))));
            if ((bits & 16) != 0)
            {
                a = fade.x;
            }
            else
            {
                a = 1.0;
            }
            if ((bits & 32) != 0)
            {
                before = fade.y;
            }
            else
            {
                before = 1.0;
            }
            previous *= (a * before);
        }
        return previous * color.w;
    }
    if (!paints(1))
    {
        found = !paints(2);
    }
    else
    {
        found = false;
    }
    if (found)
    {
        found = !paints(3);
    }
    else
    {
        found = false;
    }
    if (found)
    {
        return color;
    }
    if (kind == 1)
    {
        highp vec2 d = g.zw - g.xy;
        highp float _1824 = dot(d, d);
        if (_1824 > 0.0)
        {
            a = dot(_1493 - g.xy, d) / _1824;
        }
        else
        {
            a = 0.0;
        }
    }
    else
    {
        if (kind == 2)
        {
            if (g.z > 0.0)
            {
                a = length(_1493 - g.xy) / g.z;
            }
            else
            {
                a = 0.0;
            }
        }
        else
        {
            highp float _1859 = atan(_1493.y - g.y, _1493.x - g.x);
            if (_1859 < 0.0)
            {
                a = _1859 + 6.283185482025146484375;
            }
            else
            {
                a = _1859;
            }
            a /= 6.283185482025146484375;
        }
    }
    int tile = bits & 7;
    bool _1874 = tile == 3;
    if (_1874)
    {
        if (a < 0.0)
        {
            found = true;
        }
        else
        {
            found = a > 1.0;
        }
    }
    else
    {
        found = false;
    }
    int i;
    if (found)
    {
        i = 0;
    }
    else
    {
        i = 1;
    }
    int _1894 = i;
    if (tile == 0)
    {
        found = true;
    }
    else
    {
        found = _1874;
    }
    if (found)
    {
        a = clamp(a, 0.0, 1.0);
    }
    else
    {
        if (tile == 1)
        {
            a -= floor(a);
        }
        else
        {
            highp float _1916 = a;
            highp float _1917 = abs(_1916);
            highp float t = _1917 - (2.0 * floor(_1917 / 2.0));
            if (t > 1.0)
            {
                a = 2.0 - t;
            }
            else
            {
                a = t;
            }
        }
    }
    int _1933 = int(paint.z + 0.5);
    highp vec4 previous_1 = tableTexel(0.0, paint.w);
    highp vec4 _1935 = tableTexel(1.0, paint.w);
    highp float before_1 = _1935.x;
    found = a <= before_1;
    before = before_1;
    previous = previous_1;
    highp vec4 straight = previous_1;
    i = 1;
    bool _1502;
    highp float _1503;
    for (;;)
    {
        highp vec4 next;
        highp float offset;
        bool _1577_ladder_break = false;
        do
        {
            if (!(i < _1933))
            {
                _1577_ladder_break = true;
                break;
            }
            highp float _1949 = float(i) * 2.0;
            next = tableTexel(_1949, paint.w);
            offset = tableTexel(_1949 + 1.0, paint.w).x;
            if (!found)
            {
                _1502 = a <= offset;
            }
            else
            {
                _1502 = false;
            }
            if (_1502)
            {
                highp float span = offset - before;
                if (span > 0.0)
                {
                    _1503 = (a - before) / span;
                }
                else
                {
                    _1503 = 1.0;
                }
                found = true;
                straight = mix(previous, next, vec4(_1503));
            }
            break;
        } while(false);
        if (_1577_ladder_break)
        {
            break;
        }
        before = offset;
        previous = next;
        i++;
        continue;
    }
    if (!found)
    {
        straight = previous;
    }
    return (vec4(straight.xyz * straight.w, straight.w) * color.w) * float(_1894);
}

highp vec4 paintAt(highp vec2 p, highp vec2 gx, highp vec2 gy, highp vec4 color, highp vec4 paint, highp vec4 g)
{
    bool _1440;
    if (!paints(5))
    {
        _1440 = true;
    }
    else
    {
        _1440 = int(paint.x + 0.5) != 5;
    }
    if (_1440)
    {
        return paintOne(p, gx, gy, color, paint, g, false);
    }
    int i = 0;
    highp vec4 texel[5];
    for (;;)
    {
        bool _1452_ladder_break = false;
        do
        {
            if (!(i < 5))
            {
                _1452_ladder_break = true;
                break;
            }
            texel[i] = tableTexel(float(i), paint.w);
            break;
        } while(false);
        if (_1452_ladder_break)
        {
            break;
        }
        i++;
        continue;
    }
    return blendColors(paintOne(p, gx, gy, vec4(1.0), texel[2], texel[3], true), paintOne(p, gx, gy, vec4(1.0), texel[0], texel[1], false), int(texel[4].x + 0.5)) * color.w;
}

highp float edgeCoverage(highp float d, highp vec2 g)
{
    highp float _2199 = max(length(g), 9.9999999747524270787835121154785e-07);
    highp vec2 n = abs(g) / vec2(_2199);
    highp float _2204 = n.x;
    highp float _2205 = n.y;
    highp float _2206 = max(_2204, _2205);
    highp float _2207 = min(_2204, _2205);
    highp float _2208 = _2206 + _2207;
    highp float _2212 = clamp((0.5 * _2208) - (d / _2199), 0.0, _2208);
    highp float _2215 = max((2.0 * _2206) * _2207, 9.9999999600419720025001879548654e-13);
    highp float _2191;
    if (_2212 <= _2207)
    {
        _2191 = (_2212 * _2212) / _2215;
    }
    else
    {
        if (_2212 <= _2206)
        {
            _2191 = (_2212 - (0.5 * _2207)) / _2206;
        }
        else
        {
            highp float _2230 = _2208 - _2212;
            _2191 = 1.0 - ((_2230 * _2230) / _2215);
        }
    }
    return _2191;
}

highp vec2 pixelSteps(highp vec2 n, highp vec2 dx, highp vec2 dy)
{
    return vec2(dot(dx, n), dot(dy, n));
}

highp float roundRectCoverage(highp vec2 p, highp vec4 rect, highp vec4 radii, highp vec2 dx, highp vec2 dy)
{
    highp vec2 _2152 = min(p - rect.xy, rect.zw - p);
    highp float _2159 = max(max(radii.x, radii.y), max(radii.z, radii.w));
    bool _2097;
    if (all(greaterThanEqual(_2152, vec2(abs(dx.x) + abs(dy.x), abs(dx.y) + abs(dy.y)) * 0.5)))
    {
        if (_2152.x >= _2159)
        {
            _2097 = true;
        }
        else
        {
            _2097 = _2152.y >= _2159;
        }
    }
    else
    {
        _2097 = false;
    }
    if (_2097)
    {
        return 1.0;
    }
    highp vec2 gx = vec2(dx.x, dy.x);
    highp vec2 gy = vec2(dx.y, dy.y);
    highp float straight = clamp((edgeCoverage(rect.x - p.x, -gx) + edgeCoverage(p.x - rect.z, gx)) - 1.0, 0.0, 1.0) * clamp((edgeCoverage(rect.y - p.y, -gy) + edgeCoverage(p.y - rect.w, gy)) - 1.0, 0.0, 1.0);
    highp vec2 q = p - ((rect.xy + rect.zw) * 0.5);
    bool _2263 = q.x < 0.0;
    highp float r;
    if (_2263)
    {
        if (q.y < 0.0)
        {
            r = radii.x;
        }
        else
        {
            r = radii.w;
        }
    }
    else
    {
        if (q.y < 0.0)
        {
            r = radii.y;
        }
        else
        {
            r = radii.z;
        }
    }
    highp vec2 corner = (abs(q) - ((rect.zw - rect.xy) * 0.5)) + vec2(r);
    highp float _2286 = length(corner);
    highp vec2 _2099;
    if (_2286 > 0.0)
    {
        _2099 = corner / vec2(_2286);
    }
    else
    {
        _2099 = vec2(0.707099974155426025390625);
    }
    int _2100;
    if (_2263)
    {
        _2100 = -1;
    }
    else
    {
        _2100 = 1;
    }
    int _2303 = _2100;
    if (q.y < 0.0)
    {
        _2100 = -1;
    }
    else
    {
        _2100 = 1;
    }
    if (r > 0.0)
    {
        _2097 = corner.x > 0.0;
    }
    else
    {
        _2097 = false;
    }
    if (_2097)
    {
        _2097 = corner.y > 0.0;
    }
    else
    {
        _2097 = false;
    }
    if (_2097)
    {
        r = min(edgeCoverage(_2286 - r, pixelSteps(_2099 * vec2(float(_2303), float(_2100)), dx, dy)), straight);
    }
    else
    {
        r = straight;
    }
    return r;
}

highp vec4 arcCap(highp vec2 q, highp float radius, highp float halfSize, highp float start, highp float sweep, bool roundCaps)
{
    highp float aperture = abs(sweep) * 0.5;
    highp float _2591 = -(start + (sweep * 0.5));
    highp float _2592 = cos(_2591);
    highp float _2593 = sin(_2591);
    highp float _2601 = (_2593 * q.x) + (_2592 * q.y);
    highp vec2 p = vec2((_2592 * q.x) - (_2593 * q.y), _2601);
    int _2554;
    if (_2601 < 0.0)
    {
        _2554 = -1;
    }
    else
    {
        _2554 = 1;
    }
    int _2610 = _2554;
    p.y = abs(p.y);
    highp float _2617 = cos(aperture);
    highp float _2618 = sin(aperture);
    highp vec2 end = vec2(_2617, _2618);
    bool _2555;
    if (aperture < 3.141590118408203125)
    {
        _2555 = atan(p.y, p.x) > aperture;
    }
    else
    {
        _2555 = false;
    }
    highp vec4 field;
    if (_2555)
    {
        highp vec2 v = p - (end * radius);
        highp vec2 outward = vec2(-_2618, _2617);
        highp vec2 n = outward;
        highp float d;
        highp vec2 _2559;
        if (roundCaps)
        {
            highp float _2642 = length(v);
            if (_2642 > 0.0)
            {
                _2559 = v / vec2(_2642);
            }
            else
            {
                _2559 = outward;
            }
            n = _2559;
            d = _2642 - halfSize;
        }
        else
        {
            highp float _2656 = dot(v, outward);
            highp float _2657 = dot(v, end);
            highp float across = abs(_2657) - halfSize;
            highp float _2660 = max(_2656, 0.0);
            highp float _2661 = max(across, 0.0);
            highp float _2663 = length(vec2(_2660, _2661));
            bool _2664 = across <= 0.0;
            if (_2664)
            {
                d = _2656;
            }
            else
            {
                d = _2663;
            }
            if (_2664)
            {
                _2555 = true;
            }
            else
            {
                _2555 = _2663 <= 0.0;
            }
            if (_2555)
            {
                _2559 = outward;
            }
            else
            {
                if (_2657 < 0.0)
                {
                    _2554 = -1;
                }
                else
                {
                    _2554 = 1;
                }
                _2559 = ((outward * _2660) + ((end * float(_2554)) * _2661)) / vec2(_2663);
            }
            n = _2559;
        }
        n.y *= float(_2610);
        field = vec4(d, (_2592 * n.x) + (_2593 * n.y), ((-_2593) * n.x) + (_2592 * n.y), 1.0);
    }
    else
    {
        field = vec4(0.0, 1.0, 0.0, 0.0);
    }
    return field;
}

highp vec2 erf2(highp vec2 x)
{
    highp vec2 _2877 = vec2(ivec2(sign(x)));
    highp vec2 _2878 = abs(x);
    highp vec2 _2891 = vec2(1.0) + ((vec2(0.2783930003643035888671875) + ((vec2(0.23038899898529052734375) + ((_2878 * _2878) * 0.07810799777507781982421875)) * _2878)) * _2878);
    highp vec2 _2892 = _2891 * _2891;
    return _2877 - (_2877 / (_2892 * _2892));
}

highp float gaussian(highp float x, highp float sigma)
{
    highp float _2915 = sqrt(6.283185482025146484375);
    return exp((-(x * x)) / ((2.0 * sigma) * sigma)) / (_2915 * sigma);
}

highp float blurredRoundRect(highp vec2 p, highp vec4 rect, highp vec4 radii, highp float sigma)
{
    highp vec2 halfSize = (rect.zw - rect.xy) * 0.5;
    highp vec2 q = p - ((rect.xy + rect.zw) * 0.5);
    highp float _2803 = q.x;
    highp float _2773;
    if (_2803 < 0.0)
    {
        if (q.y < 0.0)
        {
            _2773 = radii.x;
        }
        else
        {
            _2773 = radii.w;
        }
    }
    else
    {
        if (q.y < 0.0)
        {
            _2773 = radii.y;
        }
        else
        {
            _2773 = radii.z;
        }
    }
    highp float _2826 = q.y;
    highp float _2827 = halfSize.y;
    highp float low = _2826 - _2827;
    highp float high = _2826 + _2827;
    highp float _2832 = clamp((-3.0) * sigma, low, high);
    highp float step = (clamp(3.0 * sigma, low, high) - _2832) / 4.0;
    int i = 0;
    highp float y = _2832 + (step * 0.5);
    highp float value = 0.0;
    for (;;)
    {
        highp float value_1;
        highp float y_1;
        bool _2788_ladder_break = false;
        do
        {
            if (!(i < 4))
            {
                _2788_ladder_break = true;
                break;
            }
            highp float _2852 = min((_2827 - _2773) - abs(_2826 - y), 0.0);
            highp float curved = (halfSize.x - _2773) + sqrt(max(0.0, (_2773 * _2773) - (_2852 * _2852)));
            highp float _2868 = sqrt(0.5);
            highp vec2 integral = vec2(0.5) + (erf2((vec2(_2803) + vec2(-curved, curved)) * (_2868 / sigma)) * 0.5);
            value_1 = value + (((integral.y - integral.x) * gaussian(y, sigma)) * step);
            y_1 = y + step;
            break;
        } while(false);
        if (_2788_ladder_break)
        {
            break;
        }
        i++;
        y = y_1;
        value = value_1;
        continue;
    }
    return value;
}

highp vec4 levelLoad(ivec2 _3081, int _3082)
{
    highp vec4 _3089 = texelFetch(kz_texture0, ivec3(_3081, _3082).xy, _3082);
    return _3089;
}

highp vec4 texelOf(ivec2 at, int level, ivec2 size)
{
    return levelLoad(clamp(at, ivec2(0), size - ivec2(1)), level);
}

highp float mitchell(highp float x)
{
    highp float _3121 = abs(x);
    highp float _3114;
    if (_3121 < 1.0)
    {
        _3114 = (((((7.0 * _3121) * _3121) * _3121) - ((12.0 * _3121) * _3121)) + 5.333333492279052734375) / 6.0;
    }
    else
    {
        if (_3121 < 2.0)
        {
            _3114 = (((((((-2.3333332538604736328125) * _3121) * _3121) * _3121) + ((12.0 * _3121) * _3121)) - (20.0 * _3121)) + 10.66666698455810546875) / 6.0;
        }
        else
        {
            _3114 = 0.0;
        }
    }
    return _3114;
}

highp vec4 texelsAt(highp vec2 g, highp vec2 offset, int quality, highp vec2 gx, highp vec2 gy)
{
    uvec2 _vecSize = uvec2(textureSize(kz_texture0, 0));
    uint w0 = _vecSize.x;
    uint h0 = _vecSize.y;
    if (quality == 2)
    {
        return texelOf(ivec2(floor(g) - offset), 0, ivec2(int(w0), int(h0)));
    }
    int level;
    if (quality == 1)
    {
        highp vec2 t = g - vec2(0.5);
        highp vec2 _3097 = floor(t);
        highp vec2 _3098 = t - _3097;
        highp vec4 _3099 = vec4(ivec4(0));
        highp vec4 sum = _3099;
        level = -1;
        for (;;)
        {
            bool _3029_ladder_break = false;
            do
            {
                if (!(level <= 2))
                {
                    _3029_ladder_break = true;
                    break;
                }
                highp float _3107 = float(level);
                highp float _3110 = mitchell(_3107 - _3098.y);
                int i = -1;
                for (;;)
                {
                    bool _3034_ladder_break = false;
                    do
                    {
                        if (!(i <= 2))
                        {
                            _3034_ladder_break = true;
                            break;
                        }
                        highp float _3164 = float(i);
                        sum += (texelOf(ivec2((_3097 + vec2(_3164, _3107)) - offset), 0, ivec2(int(w0), int(h0))) * (mitchell(_3164 - _3098.x) * _3110));
                        break;
                    } while(false);
                    if (_3034_ladder_break)
                    {
                        break;
                    }
                    i++;
                    continue;
                }
                break;
            } while(false);
            if (_3029_ladder_break)
            {
                break;
            }
            level++;
            continue;
        }
        sum.w = clamp(sum.w, 0.0, 1.0);
        highp vec3 _3204 = vec3(ivec3(0));
        return vec4(clamp(sum.xyz, _3204, vec3(sum.w)), sum.w);
    }
    if (quality == 3)
    {
        int _3225 = min(4, _3231);
        level = clamp(int(floor(log2(max(max(length(gx), length(gy)), 9.9999999392252902907785028219223e-09)) + 0.5)), 0, _3225);
    }
    else
    {
        level = 0;
    }
    highp float scale = 1.0 / float(1 << level);
    ivec2 _3250 = max(ivec2(int(w0 >> uint(level)), int(h0 >> uint(level))), ivec2(1));
    highp vec2 t_1 = (g * scale) - vec2(0.5);
    highp vec2 _3255 = floor(t_1);
    highp vec2 f = t_1 - _3255;
    ivec2 _3259 = ivec2(_3255 - (offset * scale));
    highp vec4 _3274 = vec4(f.x);
    return mix(mix(texelOf(_3259, level, _3250), texelOf(_3259 + ivec2(1, 0), level, _3250), _3274), mix(texelOf(_3259 + ivec2(0, 1), level, _3250), texelOf(_3259 + ivec2(1), level, _3250), _3274), vec4(f.y));
}

highp vec4 texelsInSource(highp vec2 g, Varyings v, highp vec2 dx, highp vec2 dy)
{
    highp vec2 across = (v.uv.zw - v.uv.xy) / (v.shape.zw - v.shape.xy);
    return texelsAt(g, v.params.zw, int(v.params.y + 0.5), across * dx, across * dy);
}

highp vec4 cubicSample(highp vec2 uv, highp vec2 size)
{
    highp vec2 t = (uv * size) - vec2(0.5);
    highp vec2 _3325 = floor(t);
    highp vec2 _3326 = t - _3325;
    highp vec4 _3327 = vec4(ivec4(0));
    highp vec4 sum = _3327;
    int j = -1;
    for (;;)
    {
        bool _3304_ladder_break = false;
        do
        {
            if (!(j <= 2))
            {
                _3304_ladder_break = true;
                break;
            }
            highp float _3335 = float(j);
            highp float _3338 = mitchell(_3335 - _3326.y);
            int i = -1;
            for (;;)
            {
                bool _3309_ladder_break = false;
                do
                {
                    if (!(i <= 2))
                    {
                        _3309_ladder_break = true;
                        break;
                    }
                    highp float _3344 = float(i);
                    highp vec4 _3352 = textureLod(kz_texture0, ((_3325 + vec2(_3344, _3335)) + vec2(0.5)) / size, 0.0);
                    sum += (_3352 * (mitchell(_3344 - _3326.x) * _3338));
                    break;
                } while(false);
                if (_3309_ladder_break)
                {
                    break;
                }
                i++;
                continue;
            }
            break;
        } while(false);
        if (_3304_ladder_break)
        {
            break;
        }
        j++;
        continue;
    }
    sum.w = clamp(sum.w, 0.0, 1.0);
    highp vec3 _3382 = vec3(ivec3(0));
    return vec4(clamp(sum.xyz, _3382, vec3(sum.w)), sum.w);
}

void uvSteps(Varyings v, inout highp vec2 tx, inout highp vec2 ty)
{
    if (_1326)
    {
        highp vec2 across = (v.uv.zw - v.uv.xy) / (v.shape.zw - v.shape.xy);
        tx = across * v.steps.xy;
        ty = across * v.steps.zw;
    }
}

highp vec4 sampleAt(highp vec2 uv, Varyings v, highp vec2 tx, highp vec2 ty)
{
    highp vec2 _3404 = tx;
    highp vec2 _3405 = ty;
    uvSteps(v, _3404, _3405);
    highp vec4 _3443 = textureGrad(kz_texture0, uv, _3404, _3405);
    return _3443;
}

highp vec3 srgbLight(highp vec3 c)
{
    highp vec3 _3543 = abs(c);
    bvec3 _3550 = lessThanEqual(_3543, vec3(0.040449999272823333740234375));
    highp vec3 _3553 = _3543 / vec3(12.9200000762939453125);
    highp vec3 _3562 = pow((max(_3543, vec3(0.040449999272823333740234375)) + vec3(0.054999999701976776123046875)) / vec3(1.05499994754791259765625), vec3(2.400000095367431640625));
    return vec3(ivec3(sign(c))) * vec3(_3550.x ? _3553.x : _3562.x, _3550.y ? _3553.y : _3562.y, _3550.z ? _3553.z : _3562.z);
}

highp vec3 srgbCurve(highp vec3 c)
{
    highp vec3 _3582 = abs(c);
    bvec3 _3588 = lessThanEqual(_3582, vec3(0.003130800090730190277099609375));
    highp vec3 _3589 = _3582 * 12.9200000762939453125;
    highp vec3 _3597 = (pow(max(_3582, vec3(0.003130800090730190277099609375)), vec3(0.4166666567325592041015625)) * 1.05499994754791259765625) - vec3(0.054999999701976776123046875);
    return vec3(ivec3(sign(c))) * vec3(_3588.x ? _3589.x : _3597.x, _3588.y ? _3589.y : _3597.y, _3588.z ? _3589.z : _3597.z);
}

highp vec3 saturate(highp vec3 x)
{
    return clamp(x, vec3(0.0), vec3(1.0));
}

highp vec4 imageColors(highp vec4 texel, highp float row)
{
    if (texel.w <= 0.0)
    {
        return texel;
    }
    highp vec3 light = srgbLight(texel.xyz / vec3(texel.w));
    highp vec4 r = tableTexel(0.0, row);
    highp vec3 color_1 = srgbCurve(vec3(dot(r.xyz, light), dot(tableTexel(1.0, row).xyz, light), dot(tableTexel(2.0, row).xyz, light)));
    highp vec3 color;
    if (r.w < 0.5)
    {
        color = saturate(color_1);
    }
    else
    {
        color = color_1;
    }
    return vec4(color * texel.w, texel.w);
}

highp vec4 imageGain(highp vec4 texel, highp vec4 gain, highp float row)
{
    if (texel.w <= 0.0)
    {
        return texel;
    }
    highp vec3 light = srgbLight(texel.xyz / vec3(texel.w));
    highp vec4 low = tableTexel(6.0, row);
    highp vec4 high = tableTexel(7.0, row);
    highp vec4 curve = tableTexel(8.0, row);
    highp vec3 _3648;
    if (curve.w > 0.5)
    {
        _3648 = gain.www;
    }
    else
    {
        _3648 = gain.xyz;
    }
    highp vec3 g = saturate(_3648);
    bvec3 _3689 = lessThanEqual(g, vec3(0.0));
    highp vec3 _3693 = pow(max(g, vec3(9.9999999747524270787835121154785e-07)), curve.xyz);
    highp vec3 light_1 = ((vec3(dot(tableTexel(3.0, row).xyz, light), dot(tableTexel(4.0, row).xyz, light), dot(tableTexel(5.0, row).xyz, light)) + tableTexel(9.0, row).xyz) * exp2(mix(low.xyz, high.xyz, vec3(_3689.x ? vec3(0.0).x : _3693.x, _3689.y ? vec3(0.0).y : _3693.y, _3689.z ? vec3(0.0).z : _3693.z)) * high.w)) - tableTexel(10.0, row).xyz;
    return vec4(srgbCurve(min(vec3(dot(tableTexel(0.0, row).xyz, light_1), dot(tableTexel(1.0, row).xyz, light_1), dot(tableTexel(2.0, row).xyz, light_1)), vec3(low.w))) * texel.w, texel.w);
}

highp float pathCoverage(highp float sum, bool evenOdd)
{
    highp float _3801 = abs(sum);
    if (!evenOdd)
    {
        return min(_3801, 1.0);
    }
    highp float m = _3801 - (2.0 * floor(_3801 / 2.0));
    highp float _3795;
    if (m <= 1.0)
    {
        _3795 = m;
    }
    else
    {
        _3795 = 2.0 - m;
    }
    return _3795;
}

highp float roundRectDistance(highp vec2 p, highp vec4 rect, highp vec4 radii)
{
    highp vec2 q = p - ((rect.xy + rect.zw) * 0.5);
    highp float r;
    if (q.x < 0.0)
    {
        if (q.y < 0.0)
        {
            r = radii.x;
        }
        else
        {
            r = radii.w;
        }
    }
    else
    {
        if (q.y < 0.0)
        {
            r = radii.y;
        }
        else
        {
            r = radii.z;
        }
    }
    highp vec2 d = (abs(q) - ((rect.zw - rect.xy) * 0.5)) + vec2(r);
    highp vec2 _3909 = vec2(ivec2(0));
    return (min(max(d.x, d.y), 0.0) + length(max(d, _3909))) - r;
}

highp vec4 tableLoad_1(ivec2 _3975)
{
    highp vec4 _3982 = texelFetch(kz_texture0, ivec3(_3975, 0).xy, 0);
    return _3982;
}

highp vec2 maskTexcoord(highp vec2 texel)
{
    return (floor(texel) + vec2(0.5)) * uniforms.texels.xy;
}

highp float clipCoverage(highp vec2 pixel, int count, highp float row)
{
    int i = 0;
    highp float inside = 1.0;
    highp float c;
    bool within;
    highp float _4072;
    for (;;)
    {
        highp float inside_1;
        bool _4075_ladder_break = false;
        do
        {
            if (!(i < count))
            {
                _4075_ladder_break = true;
                break;
            }
            highp float x = float(i) * 6.0;
            highp vec4 head = tableTexel(x, row);
            highp vec4 a = tableTexel(x + 1.0, row);
            highp vec4 b = tableTexel(x + 2.0, row);
            if (head.x > 0.5)
            {
                if (all(greaterThanEqual(pixel, b.xy)))
                {
                    within = all(lessThan(pixel, b.zw));
                }
                else
                {
                    within = false;
                }
                highp vec4 _4142 = textureLod(kz_texture4, maskTexcoord(pixel - a.xy), 0.0);
                if (within)
                {
                    c = pathCoverage(_4142.x, head.z > 0.5);
                }
                else
                {
                    c = 0.0;
                }
            }
            else
            {
                highp vec3 r0 = tableTexel(x + 3.0, row).xyz;
                highp vec3 r1 = tableTexel(x + 4.0, row).xyz;
                highp vec3 r2 = tableTexel(x + 5.0, row).xyz;
                highp vec3 h = vec3(pixel, 1.0);
                highp float _4166 = dot(r2, h);
                highp vec2 p = vec2(dot(r0, h), dot(r1, h)) / vec2(_4166);
                highp float _4171 = r2.x;
                highp float _4172 = p.x;
                highp float _4176 = p.y;
                highp float _4183 = r2.y;
                if (_4166 > 0.0)
                {
                    c = roundRectCoverage(p, a, b, vec2(r0.x - (_4171 * _4172), r1.x - (_4171 * _4176)) / vec2(_4166), vec2(r0.y - (_4183 * _4172), r1.y - (_4183 * _4176)) / vec2(_4166));
                }
                else
                {
                    c = 0.0;
                }
            }
            if (head.y > 0.5)
            {
                _4072 = 1.0 - c;
            }
            else
            {
                _4072 = c;
            }
            inside_1 = inside * _4072;
            break;
        } while(false);
        if (_4075_ladder_break)
        {
            break;
        }
        i++;
        inside = inside_1;
        continue;
    }
    return inside;
}

highp vec4 saturate(highp vec4 x)
{
    return clamp(x, vec4(0.0), vec4(1.0));
}

highp vec4 applyFilters(highp vec4 color, highp vec4 _filter)
{
    int count = int(_filter.x + 0.5);
    highp vec4 c;
    if (color.w > 0.0)
    {
        c = vec4(color.xyz / vec3(color.w), color.w);
    }
    else
    {
        c = vec4(0.0);
    }
    int i = 0;
    highp vec4 c_1;
    for (;;)
    {
        bool _4247_ladder_break = false;
        do
        {
            if (!(i < count))
            {
                _4247_ladder_break = true;
                break;
            }
            highp float x = float(i) * 6.0;
            highp vec4 head = tableTexel(x, _filter.y);
            int kind = int(head.x + 0.5);
            highp vec4 a = tableTexel(x + 1.0, _filter.y);
            highp vec4 b = tableTexel(x + 2.0, _filter.y);
            if (kind == 1)
            {
                c_1 = saturate(vec4(dot(a, c), dot(b, c), dot(tableTexel(x + 3.0, _filter.y), c), dot(tableTexel(x + 4.0, _filter.y), c)) + tableTexel(x + 5.0, _filter.y));
            }
            else
            {
                if (kind == 2)
                {
                    c_1 = vec4(saturate((c.xyz * a.xyz) + b.xyz), c.w);
                }
                else
                {
                    highp float _4342 = a.w;
                    highp vec4 tinted = blendColors(vec4(a.xyz * _4342, _4342), vec4(c.xyz * c.w, c.w), int(head.y + 0.5));
                    highp float _4355 = tinted.w;
                    if (_4355 > 0.0)
                    {
                        c_1 = vec4(saturate(tinted.xyz / vec3(_4355)), min(_4355, 1.0));
                    }
                    else
                    {
                        c_1 = vec4(0.0);
                    }
                }
            }
            break;
        } while(false);
        if (_4247_ladder_break)
        {
            break;
        }
        c = c_1;
        i++;
        continue;
    }
    if (count > 0)
    {
        c = vec4(c.xyz * c.w, c.w);
    }
    else
    {
        c = color;
    }
    return c;
}

highp vec4 shade(Varyings v, highp vec2 dx, highp vec2 dy, highp vec2 tx, highp vec2 ty)
{
    highp vec2 _1142 = tx;
    highp vec2 _1143 = ty;
    int kind = int(v.kindFlags.x + 0.5);
    int flags = int(v.kindFlags.y + 0.5) & FLAGS;
    highp vec2 _1144;
    highp vec2 _1145;
    if (_1326)
    {
        _1144 = v.steps.xy;
        _1145 = v.steps.zw;
    }
    else
    {
        _1144 = dx;
        _1145 = dy;
    }
    bool _1338 = kind == 10;
    highp vec2 painted;
    if (_1338)
    {
        painted = v.texcoord;
    }
    else
    {
        painted = v.local;
    }
    highp vec2 gx;
    if (_1338)
    {
        gx = _1142;
    }
    else
    {
        gx = _1144;
    }
    highp vec2 gy;
    if (_1338)
    {
        gy = _1143;
    }
    else
    {
        gy = _1145;
    }
    if ((flags & 4) != 0)
    {
        highp vec3 h = vec3(v.local, 1.0);
        highp float _1379 = dot(v.shape.xyz, h);
        highp vec2 painted_1 = vec2(dot(v.radii.xyz, h), dot(v.uv.xyz, h)) / vec2(_1379);
        highp vec2 jx = (v.radii.xy - (v.shape.xy * painted_1.x)) / vec2(_1379);
        highp vec2 jy = (v.uv.xy - (v.shape.xy * painted_1.y)) / vec2(_1379);
        painted = painted_1;
        gx = vec2(dot(jx, gx), dot(jy, gx));
        gy = vec2(dot(jx, gy), dot(jy, gy));
    }
    bool aliased = (flags & 16) != 0;
    if (aliased)
    {
        _1144 *= 9.9999997473787516355514526367188e-05;
        _1145 *= 9.9999997473787516355514526367188e-05;
    }
    highp vec4 paint = paintAt(painted, gx, gy, v.color, v.paint, v.gradient);
    bool edged = (flags & 2) != 0;
    bool inTexels = (flags & 64) != 0;
    highp vec2 halfTexel;
    if (inTexels)
    {
        halfTexel = vec2(0.5);
    }
    else
    {
        halfTexel = v.params.zw;
    }
    highp vec2 texcoord;
    if (edged)
    {
        texcoord = clamp(v.texcoord, min(v.uv.xy, v.uv.zw) + halfTexel, max(v.uv.xy, v.uv.zw) - halfTexel);
    }
    else
    {
        texcoord = v.texcoord;
    }
    highp float edge;
    if (edged)
    {
        edge = roundRectCoverage(v.local, v.shape, vec4(0.0), _1144, _1145);
    }
    else
    {
        edge = 1.0;
    }
    bool _1152;
    if (drawn(0))
    {
        _1152 = kind == 0;
    }
    else
    {
        _1152 = false;
    }
    highp float cover;
    highp vec4 src;
    if (_1152)
    {
        src = paint;
        cover = roundRectCoverage(v.local, v.shape, v.radii, _1144, _1145);
    }
    else
    {
        if (drawn(1))
        {
            _1152 = kind == 1;
        }
        else
        {
            _1152 = false;
        }
        if (_1152)
        {
            highp vec4 _2413 = vec4(ivec4(0));
            src = paint;
            cover = clamp(roundRectCoverage(v.local, v.shape, v.radii, _1144, _1145) - roundRectCoverage(v.local, vec4(v.shape.xy + vec2(v.params.x), v.shape.zw - vec2(v.params.x)), max(v.radii - vec4(v.params.x), _2413), _1144, _1145), 0.0, 1.0);
        }
        else
        {
            if (drawn(2))
            {
                _1152 = kind == 2;
            }
            else
            {
                _1152 = false;
            }
            if (_1152)
            {
                highp vec2 _2438 = v.shape.zw - v.shape.xy;
                highp float _2439 = length(_2438);
                highp vec2 dir;
                if (_2439 > 0.0)
                {
                    dir = _2438 / vec2(_2439);
                }
                else
                {
                    dir = vec2(1.0, 0.0);
                }
                highp vec2 side = vec2(-dir.y, dir.x);
                highp vec2 d = v.local - v.shape.xy;
                highp float _2460 = _2439 * 0.5;
                highp float along = dot(d, dir) - _2460;
                highp float _2462 = dot(d, side);
                highp float reach = _2460 + v.params.x;
                highp vec2 gSide = pixelSteps(side, _1144, _1145);
                highp vec2 gDir = pixelSteps(dir, _1144, _1145);
                src = paint;
                cover = clamp((edgeCoverage(_2462 - v.params.x, gSide) + edgeCoverage((-_2462) - v.params.x, -gSide)) - 1.0, 0.0, 1.0) * clamp((edgeCoverage(along - reach, gDir) + edgeCoverage((-along) - reach, -gDir)) - 1.0, 0.0, 1.0);
            }
            else
            {
                if (drawn(3))
                {
                    _1152 = kind == 3;
                }
                else
                {
                    _1152 = false;
                }
                if (_1152)
                {
                    highp vec2 q = v.local - v.shape.xy;
                    highp float _2511 = length(q);
                    if (_2511 > 0.0)
                    {
                        painted = q / vec2(_2511);
                    }
                    else
                    {
                        painted = vec2(1.0, 0.0);
                    }
                    highp vec2 g = pixelSteps(painted, _1144, _1145);
                    highp vec4 cap = arcCap(q, v.shape.z, v.params.x, v.params.y, v.params.z, v.params.w > 0.5);
                    if (cap.w > 0.5)
                    {
                        edge = edgeCoverage(cap.x, pixelSteps(cap.yz, _1144, _1145));
                    }
                    else
                    {
                        edge = clamp((edgeCoverage((_2511 - v.shape.z) - v.params.x, g) + edgeCoverage((v.shape.z - v.params.x) - _2511, -g)) - 1.0, 0.0, 1.0);
                    }
                    src = paint;
                    cover = edge;
                }
                else
                {
                    if (drawn(4))
                    {
                        _1152 = kind == 4;
                    }
                    else
                    {
                        _1152 = false;
                    }
                    if (_1152)
                    {
                        if (v.params.x > 0.00999999977648258209228515625)
                        {
                            cover = blurredRoundRect(v.local, v.shape, v.radii, v.params.x);
                        }
                        else
                        {
                            cover = roundRectCoverage(v.local, v.shape, v.radii, _1144, _1145);
                        }
                        if (v.params.y > 0.5)
                        {
                            edge = (1.0 - cover) * roundRectCoverage(v.local, v.gradient, v.uv, _1144, _1145);
                        }
                        else
                        {
                            edge = cover;
                        }
                        src = paint;
                        cover = edge;
                    }
                    else
                    {
                        if (drawn(5))
                        {
                            _1152 = kind == 5;
                        }
                        else
                        {
                            _1152 = false;
                        }
                        if (_1152)
                        {
                            if (inTexels)
                            {
                                src = texelsInSource(texcoord, v, _1144, _1145);
                            }
                            else
                            {
                                if (v.params.y > 0.5)
                                {
                                    src = cubicSample(texcoord, vec2(0.5) / v.params.zw);
                                }
                                else
                                {
                                    src = sampleAt(texcoord, v, _1142, _1143);
                                }
                            }
                            bool colored = v.params.x > 0.5;
                            highp vec4 _1156;
                            if (colored)
                            {
                                _1156 = vec4(src.xyz * src.w, src.w) * v.color.w;
                            }
                            else
                            {
                                _1156 = paint;
                            }
                            if (colored)
                            {
                                cover = 1.0;
                            }
                            else
                            {
                                cover = src.w;
                            }
                            src = _1156;
                            cover *= edge;
                        }
                        else
                        {
                            if (drawn(6))
                            {
                                _1152 = kind == 6;
                            }
                            else
                            {
                                _1152 = false;
                            }
                            if (_1152)
                            {
                                if (inTexels)
                                {
                                    src = texelsInSource(texcoord, v, _1144, _1145);
                                }
                                else
                                {
                                    if (v.params.y > 0.5)
                                    {
                                        src = cubicSample(texcoord, vec2(0.5) / v.params.zw);
                                    }
                                    else
                                    {
                                        src = sampleAt(texcoord, v, _1142, _1143);
                                    }
                                }
                                if ((flags & 128) != 0)
                                {
                                    src = imageColors(src, v.color.x);
                                }
                                if ((flags & 256) != 0)
                                {
                                    uvSteps(v, _1142, _1143);
                                    highp vec4 _3638 = textureGrad(kz_texture1, (texcoord * v.gradient.xy) + v.gradient.zw, _1142 * v.gradient.xy, _1143 * v.gradient.xy);
                                    src = imageGain(src, _3638, v.color.x);
                                }
                                src *= v.params.x;
                                cover = edge;
                            }
                            else
                            {
                                if (drawn(7))
                                {
                                    _1152 = kind == 7;
                                }
                                else
                                {
                                    _1152 = false;
                                }
                                if (_1152)
                                {
                                    bool mixed = (flags & 8) != 0;
                                    highp vec4 _3765 = textureLod(kz_texture0, (clamp(v.local, v.params.xy + vec2(0.5), v.params.zw - vec2(0.5)) - v.params.xy) * v.uv.zw, 0.0);
                                    if (mixed)
                                    {
                                        edge = 1.0;
                                    }
                                    else
                                    {
                                        edge = v.color.w;
                                    }
                                    if ((flags & 1) != 0)
                                    {
                                        highp vec4 _3787 = textureLod(kz_texture1, (v.local - v.radii.xy) * uniforms.texels.xy, 0.0);
                                        cover = pathCoverage(_3787.x, false);
                                    }
                                    else
                                    {
                                        cover = roundRectCoverage(v.local, v.shape, v.radii, _1144, _1145);
                                    }
                                    if (mixed)
                                    {
                                        cover *= v.color.w;
                                    }
                                    src = _3765 * edge;
                                }
                                else
                                {
                                    if (drawn(9))
                                    {
                                        _1152 = kind == 9;
                                    }
                                    else
                                    {
                                        _1152 = false;
                                    }
                                    if (_1152)
                                    {
                                        highp float d_1 = -roundRectDistance(v.local, v.shape, v.radii);
                                        if (d_1 > 0.0)
                                        {
                                            if (v.params.y <= 0.0)
                                            {
                                                _1152 = true;
                                            }
                                            else
                                            {
                                                _1152 = d_1 < (v.params.y - 0.0009765625);
                                            }
                                        }
                                        else
                                        {
                                            _1152 = false;
                                        }
                                        if (_1152)
                                        {
                                            highp float _3940 = 1.0 - clamp(d_1 / v.params.x, 0.0, 1.0);
                                            edge = max(exp(((-4.0) * _3940) * _3940) - 0.017999999225139617919921875, 0.0);
                                        }
                                        else
                                        {
                                            edge = 0.0;
                                        }
                                        src = paint;
                                        cover = edge;
                                    }
                                    else
                                    {
                                        if (drawn(8))
                                        {
                                            _1152 = kind == 8;
                                        }
                                        else
                                        {
                                            _1152 = false;
                                        }
                                        if (_1152)
                                        {
                                            src = paint;
                                            cover = pathCoverage(tableLoad_1(ivec2(floor(v.local - v.params.xy))).x, v.params.z > 0.5);
                                        }
                                        else
                                        {
                                            if (drawn(10))
                                            {
                                                _1152 = _1338;
                                            }
                                            else
                                            {
                                                _1152 = false;
                                            }
                                            if (_1152)
                                            {
                                                if (v.params.z > 0.5)
                                                {
                                                    src = blendColors(paint, v.vertexColor, int(v.params.x + 0.5));
                                                }
                                                else
                                                {
                                                    src = paint;
                                                }
                                                src *= v.params.y;
                                                cover = 1.0;
                                            }
                                            else
                                            {
                                                src = paint;
                                                cover = 0.0;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if (aliased)
    {
        int _1157;
        if (cover > 0.5)
        {
            _1157 = 1;
        }
        else
        {
            _1157 = 0;
        }
        cover = float(_1157);
    }
    if (_4046)
    {
        cover *= clipCoverage(v.position.xy + uniforms.origin.xy, int(v._filter.z + 0.5), v._filter.w);
    }
    if (_4228)
    {
        src = applyFilters(src, v._filter);
    }
    return finish(src, cover, v.position.xy);
}

void main()
{
    Varyings _10 = Varyings(gl_FragCoord, kz_v0, kz_v1, kz_v2, kz_v3, kz_v4, kz_v5, kz_v6, kz_v7, kz_v8, kz_v9, kz_v10, kz_v11, kz_v12, kz_v13, kz_v14, kz_v15);
    highp vec2 _109 = vec2(ivec2(0));
    highp vec2 _116 = _10.kindFlags;
    int instanceKind = int(_116.x + 0.5);
    bool exact;
    if (uniforms.origin.z > 0.5)
    {
        exact = instanceKind != 10;
    }
    else
    {
        exact = false;
    }
    if (exact)
    {
        exact = any(notEqual(_10.steps, vec4(0.0)));
    }
    else
    {
        exact = false;
    }
    if (exact)
    {
        highp vec2 q = (_10.position.xy + uniforms.origin.xy) - _10.move;
        highp float _168 = q.x;
        highp float _172 = q.y;
        _10.local = vec2((_10.steps.x * _168) + (_10.steps.z * _172), (_10.steps.y * _168) + (_10.steps.w * _172));
        if (instanceKind == 5)
        {
            exact = true;
        }
        else
        {
            exact = instanceKind == 6;
        }
        if (exact)
        {
            _10.texcoord = mix(_10.uv.xy, _10.uv.zw, (_10.local - _10.shape.xy) / (_10.shape.zw - _10.shape.xy));
        }
    }
    highp vec2 dx;
    highp vec2 dy;
    highp vec2 tx;
    highp vec2 ty;
    if (_222)
    {
        highp float q_1 = 1.0 / _10.w;
        highp vec2 lq = _10.local * q_1;
        dx = (ddx(lq) - (_10.local * ddx(q_1))) / vec2(q_1);
        dy = (ddy(lq) - (_10.local * ddy(q_1))) / vec2(q_1);
        tx = ddx(_10.texcoord);
        ty = ddy(_10.texcoord);
    }
    else
    {
        dx = _109;
        dy = _109;
        tx = _109;
        ty = _109;
    }
    bool _284 = drawn(0);
    if (_284)
    {
        exact = true;
    }
    else
    {
        exact = drawn(7);
    }
    if (exact)
    {
        exact = uniforms.origin.z <= 0.5;
    }
    else
    {
        exact = false;
    }
    bool quick;
    if (exact)
    {
        highp vec4 _315 = abs(_10.inside);
        if (_315.x <= 1.0)
        {
            exact = _315.y <= 1.0;
        }
        else
        {
            exact = false;
        }
        if (exact)
        {
            exact = true;
        }
        else
        {
            if (_315.z <= 1.0)
            {
                exact = _315.w <= 1.0;
            }
            else
            {
                exact = false;
            }
        }
        quick = exact;
    }
    else
    {
        quick = false;
    }
    highp vec4 result;
    if (quick)
    {
        bool layer;
        if (drawn(7))
        {
            if (!_284)
            {
                exact = true;
            }
            else
            {
                exact = int(_10.kindFlags.x + 0.5) == 7;
            }
            layer = exact;
        }
        else
        {
            layer = false;
        }
        if (layer)
        {
            highp vec4 _374 = textureLod(kz_texture0, _10.texcoord, 0.0);
            result = _374 * _10.color.w;
        }
        else
        {
            result = _10.color;
        }
        result = finish(result, 1.0, _10.position.xy);
    }
    else
    {
        Varyings _23 = _10;
        result = shade(_23, dx, dy, tx, ty);
    }
    entryPointParam_fs = result;
}

