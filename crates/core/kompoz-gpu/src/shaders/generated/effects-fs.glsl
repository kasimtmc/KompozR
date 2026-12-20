#version 300 es
precision mediump float;
precision highp int;

layout(std140) uniform Uniforms_std430
{
    highp vec4 toClip;
    highp vec4 map;
    highp vec4 valid;
    highp vec4 params;
    highp vec4 extra;
    highp vec4 mask;
    highp vec4 geometry;
    highp vec4 origin;
} uniforms;

uniform highp sampler2D kz_texture1;
uniform highp sampler2D kz_texture0;

in highp vec2 kz_v0;
layout(location = 0) out highp vec4 entryPointParam_fs;

highp float fraction(highp vec2 c)
{
    highp vec2 _214 = vec2(ivec2(0));
    highp vec2 _217 = max(c - uniforms.origin.xy, _214);
    highp float _201;
    if (uniforms.mask.x < 1.5)
    {
        highp vec2 ba = uniforms.geometry.zw - uniforms.geometry.xy;
        highp float _230 = dot(ba, ba);
        if (_230 > 0.0)
        {
            _201 = clamp(dot(_217 - uniforms.geometry.xy, ba) / _230, 0.0, 1.0);
        }
        else
        {
            _201 = 0.0;
        }
        return _201;
    }
    if (uniforms.geometry.z > 0.0)
    {
        _201 = clamp(distance(_217, uniforms.geometry.xy) / uniforms.geometry.z, 0.0, 1.0);
    }
    else
    {
        _201 = 0.0;
    }
    return _201;
}

highp vec4 tableLoad(ivec2 _298)
{
    highp vec4 _306 = texelFetch(kz_texture1, ivec3(_298, 0).xy, 0);
    return _306;
}

highp float intensity(highp float fraction_1)
{
    int _289 = int(uniforms.mask.z + 0.5);
    int row = int(uniforms.mask.y + 0.5);
    highp vec2 a_1 = tableLoad(ivec2(0, row)).xy;
    if (fraction_1 <= a_1.x)
    {
        return a_1.y;
    }
    highp vec2 a = a_1;
    int i = 1;
    bool between;
    highp float result;
    for (;;)
    {
        highp vec2 b;
        bool _270_ladder_break = false;
        do
        {
            if (!(i < _289))
            {
                between = false;
                result = 0.0;
                _270_ladder_break = true;
                break;
            }
            b = tableLoad(ivec2(i, row)).xy;
            if (fraction_1 >= a.x)
            {
                between = fraction_1 <= b.x;
            }
            else
            {
                between = false;
            }
            if (between)
            {
                between = true;
                result = mix(a.y, b.y, clamp((fraction_1 - a.x) / max(b.x - a.x, 9.9999997473787516355514526367188e-05), 0.0, 1.0));
                _270_ladder_break = true;
                break;
            }
            break;
        } while(false);
        if (_270_ladder_break)
        {
            break;
        }
        a = b;
        i++;
        continue;
    }
    if (!between)
    {
        result = a.y;
    }
    return result;
}

highp vec4 content(highp vec2 p)
{
    highp vec4 _395 = textureLod(kz_texture0, ((p * uniforms.map.xy) + uniforms.map.zw) * uniforms.extra.zw, 0.0);
    return _395;
}

highp float gaussian(highp float x, highp float sigma)
{
    return exp((-(x * x)) / ((2.0 * sigma) * sigma));
}

highp vec4 progressive(highp vec2 c)
{
    highp vec2 axis;
    if (uniforms.params.z > 0.5)
    {
        axis = vec2(0.0, 1.0);
    }
    else
    {
        axis = vec2(1.0, 0.0);
    }
    highp float _153 = dot(uniforms.valid.xy, axis);
    highp float _157 = dot(uniforms.valid.zw, axis);
    int side;
    if (uniforms.params.y > 2.5)
    {
        side = 1;
    }
    else
    {
        side = 0;
    }
    int _169 = side;
    highp float _170 = float(_169);
    highp float over;
    if (uniforms.mask.x > 2.5)
    {
        highp vec4 _192 = textureLod(kz_texture1, c * uniforms.origin.zw, 0.0);
        over = _192.w;
    }
    else
    {
        over = intensity(fraction(c));
    }
    highp float radius = uniforms.params.w * clamp(over, 0.0, 1.0);
    highp float _376 = floor(radius);
    highp vec4 sum_2 = content(c);
    if (_376 < 1.0)
    {
        return sum_2;
    }
    highp float _402 = max(radius / 2.0, 1.0);
    highp float i = 1.0;
    highp float weights = 1.0;
    highp vec4 sum = sum_2;
    highp vec4 sum_1;
    for (;;)
    {
        bool _102_ladder_break = false;
        do
        {
            if (!(i < 150.0))
            {
                _102_ladder_break = true;
                break;
            }
            if (i >= _376)
            {
                _102_ladder_break = true;
                break;
            }
            highp float high1 = gaussian(i + 1.0, _402);
            highp float w = gaussian(i, _402) + high1;
            highp vec2 _437 = axis * ((i + (high1 / w)) * uniforms.extra.x);
            side = -1;
            sum_1 = sum;
            for (;;)
            {
                highp float weights_1;
                bool _109_ladder_break = false;
                do
                {
                    if (!(side <= 1))
                    {
                        _109_ladder_break = true;
                        break;
                    }
                    highp vec2 p = c + (_437 * float(side));
                    highp float _450 = dot(p, axis);
                    highp float inside = step(_153, _450) * (1.0 - step(_157, _450));
                    weights_1 = weights + (w * max(inside, _170));
                    if (inside > 0.0)
                    {
                        sum_1 += (content(p) * w);
                    }
                    break;
                } while(false);
                if (_109_ladder_break)
                {
                    break;
                }
                side += 2;
                weights = weights_1;
                continue;
            }
            break;
        } while(false);
        if (_102_ladder_break)
        {
            break;
        }
        i += 2.0;
        sum = sum_1;
        continue;
    }
    highp float _492 = gaussian(_376, _402) * ((_376 - (2.0 * floor(_376 / 2.0))) * (1.0 - step(150.0, _376)));
    side = -1;
    sum_1 = sum;
    for (;;)
    {
        highp float weights_2;
        bool _126_ladder_break = false;
        do
        {
            if (!(side <= 1))
            {
                _126_ladder_break = true;
                break;
            }
            highp vec2 p_1 = c + ((axis * float(side)) * (_376 * uniforms.extra.x));
            highp float _507 = dot(p_1, axis);
            highp float inside_1 = step(_153, _507) * (1.0 - step(_157, _507));
            weights_2 = weights + (_492 * max(inside_1, _170));
            if (inside_1 > 0.0)
            {
                sum_1 += (content(p_1) * _492);
            }
            break;
        } while(false);
        if (_126_ladder_break)
        {
            break;
        }
        side += 2;
        weights = weights_2;
        continue;
    }
    return sum_1 / vec4(weights);
}

highp float tiled(highp float t, highp float low, highp float high, int tile)
{
    highp float n = high - low;
    bool _607;
    if (t >= low)
    {
        _607 = t < high;
    }
    else
    {
        _607 = false;
    }
    if (_607)
    {
        return t;
    }
    if (tile == 0)
    {
        return clamp(t, low, high - 1.0);
    }
    if (tile == 1)
    {
        highp float _641 = t - low;
        return low + (_641 - (n * floor((_641 + 0.5) / n)));
    }
    if (tile == 2)
    {
        highp float _651 = t - low;
        highp float _652 = 2.0 * n;
        highp float m = _651 - (_652 * floor((_651 + 0.5) / _652));
        highp float _608;
        if (m < n)
        {
            _608 = m;
        }
        else
        {
            _608 = (_652 - 1.0) - m;
        }
        return low + _608;
    }
    return -1.0;
}

highp vec4 fetch(highp vec2 t)
{
    int tile = int(uniforms.params.y + 0.5);
    highp float x = tiled(t.x, uniforms.valid.x, uniforms.valid.z, tile);
    highp float y = tiled(t.y, uniforms.valid.y, uniforms.valid.w, tile);
    bool _582;
    if (x < 0.0)
    {
        _582 = true;
    }
    else
    {
        _582 = y < 0.0;
    }
    if (_582)
    {
        return vec4(0.0);
    }
    highp vec4 _697 = textureLod(kz_texture0, (vec2(x, y) + vec2(0.5)) * uniforms.extra.zw, 0.0);
    return _697;
}

void main()
{
    highp vec2 _58 = floor(kz_v0);
    if (int(uniforms.params.x + 0.5) == 2)
    {
        entryPointParam_fs = progressive(_58 + vec2(0.5));
        return;
    }
    highp vec2 first = (_58 * uniforms.map.xy) + uniforms.map.zw;
    int i;
    highp vec4 sum;
    if (int(uniforms.params.x + 0.5) == 0)
    {
        int fx = int(uniforms.map.x + 0.5);
        int fy = int(uniforms.map.y + 0.5);
        i = 0;
        sum = vec4(0.0);
        for (;;)
        {
            bool _23_ladder_break = false;
            do
            {
                if (!(i < fy))
                {
                    _23_ladder_break = true;
                    break;
                }
                int i_1 = 0;
                for (;;)
                {
                    highp vec4 sum_1;
                    bool _28_ladder_break = false;
                    do
                    {
                        if (!(i_1 < fx))
                        {
                            _28_ladder_break = true;
                            break;
                        }
                        sum_1 = sum + fetch(first + vec2(float(i_1), float(i)));
                        break;
                    } while(false);
                    if (_28_ladder_break)
                    {
                        break;
                    }
                    i_1++;
                    sum = sum_1;
                    continue;
                }
                break;
            } while(false);
            if (_23_ladder_break)
            {
                break;
            }
            i++;
            continue;
        }
        entryPointParam_fs = sum / vec4(float(fx * fy));
        return;
    }
    highp vec2 _15;
    if (uniforms.params.z > 0.5)
    {
        _15 = vec2(0.0, 1.0);
    }
    else
    {
        _15 = vec2(1.0, 0.0);
    }
    int _739 = int(uniforms.extra.x + 0.5);
    i = 1;
    sum = fetch(first);
    highp float weights = 1.0;
    for (;;)
    {
        highp vec4 sum_2;
        highp float weights_1;
        bool _47_ladder_break = false;
        do
        {
            if (!(i <= _739))
            {
                _47_ladder_break = true;
                break;
            }
            highp float _755 = exp((-float(i * i)) / ((2.0 * uniforms.params.w) * uniforms.params.w));
            highp vec2 _759 = _15 * float(i);
            sum_2 = sum + ((fetch(first - _759) + fetch(first + _759)) * _755);
            weights_1 = weights + (2.0 * _755);
            break;
        } while(false);
        if (_47_ladder_break)
        {
            break;
        }
        i++;
        sum = sum_2;
        weights = weights_1;
        continue;
    }
    entryPointParam_fs = sum / vec4(weights);
}

