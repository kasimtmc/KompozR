#version 300 es
precision mediump float;
precision highp int;

flat in highp vec2 kz_v2;
flat in highp vec4 kz_v0;
flat in highp float kz_v1;
layout(location = 0) out highp vec4 entryPointParam_fs;

highp float rampIntegral(highp float t)
{
    highp float _202;
    if (t <= 0.0)
    {
        _202 = t;
    }
    else
    {
        if (t < 1.0)
        {
            _202 = t - ((0.5 * t) * t);
        }
        else
        {
            _202 = 0.5;
        }
    }
    return _202;
}

void main()
{
    highp vec2 cell = floor(gl_FragCoord.xy) - kz_v2;
    int _7;
    if (kz_v0.w > kz_v0.y)
    {
        _7 = 1;
    }
    else
    {
        _7 = -1;
    }
    highp float sign = float(_7);
    highp vec2 from;
    highp float covered;
    if (kz_v1 > 0.5)
    {
        highp vec2 middle = cell + vec2(0.5);
        highp float _83 = middle.y;
        bool _16;
        if (min(kz_v0.y, kz_v0.w) < _83)
        {
            _16 = _83 <= max(kz_v0.y, kz_v0.w);
        }
        else
        {
            _16 = false;
        }
        if (_16)
        {
            if (abs(kz_v0.w - _83) < abs(kz_v0.y - _83))
            {
                from = kz_v0.zw;
            }
            else
            {
                from = kz_v0.xy;
            }
            if ((from.x + (((_83 - from.y) * (kz_v0.z - kz_v0.x)) / (kz_v0.w - kz_v0.y))) < middle.x)
            {
                covered = sign;
            }
            else
            {
                covered = 0.0;
            }
        }
        else
        {
            covered = 0.0;
        }
        entryPointParam_fs = vec4(covered, 0.0, 0.0, 0.0);
        return;
    }
    highp float _136 = cell.y;
    highp float _137 = max(min(kz_v0.y, kz_v0.w), _136);
    highp float _141 = min(max(kz_v0.y, kz_v0.w), _136 + 1.0);
    highp float height = _141 - _137;
    if (height <= 0.0)
    {
        entryPointParam_fs = vec4(0.0);
        return;
    }
    highp float dxdy = (kz_v0.z - kz_v0.x) / (kz_v0.w - kz_v0.y);
    if (abs(kz_v0.w - _137) < abs(kz_v0.y - _137))
    {
        from = kz_v0.zw;
    }
    else
    {
        from = kz_v0.xy;
    }
    highp float near = from.x - cell.x;
    highp float xa = near + ((_137 - from.y) * dxdy);
    highp float xb = near + ((_141 - from.y) * dxdy);
    highp float _177 = min(xa, xb);
    highp float _178 = max(xa, xb);
    if (_178 <= 0.0)
    {
        covered = 1.0;
    }
    else
    {
        if (_177 >= 1.0)
        {
            covered = 0.0;
        }
        else
        {
            highp float _187 = _178 - _177;
            if (_187 < 0.00390625)
            {
                covered = clamp(1.0 - (0.5 * (xa + xb)), 0.0, 1.0);
            }
            else
            {
                covered = (rampIntegral(_178) - rampIntegral(_177)) / _187;
            }
        }
    }
    entryPointParam_fs = vec4((sign * height) * covered, 0.0, 0.0, 0.0);
}

