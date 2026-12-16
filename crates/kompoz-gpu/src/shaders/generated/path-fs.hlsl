// Rewritten for Direct3D 11 by `cargo xtask shaders` (see its rewrite_hlsl).
#pragma pack_matrix(row_major)
#ifdef SLANG_HLSL_ENABLE_NVAPI
#include "nvHLSLExtns.h"
#endif

#ifndef __DXC_VERSION_MAJOR
// warning X3557: loop doesn't seem to do anything, forcing loop to unroll
#pragma warning(disable : 3557)
#endif

float rampIntegral_0(float t_0)
{
    float _S1;
    if(t_0 <= 0.0f)
    {
        _S1 = t_0;
    }
    else
    {
        if(t_0 < 1.0f)
        {
            _S1 = t_0 - 0.5f * t_0 * t_0;
        }
        else
        {
            _S1 = 0.5f;
        }
    }
    return _S1;
}

struct Varyings_0
{
    float4 position_0 : SV_Position;
    nointerpolation float4 edge_0 : EDGE;
    nointerpolation float aliased_0 : ALIASED;
    nointerpolation float2 offset_0 : OFFSET;
};

float4 fs(Varyings_0 v_0) : SV_TARGET
{
    float2 cell_0 = floor(v_0.position_0.xy) - v_0.offset_0;
    float4 _S2 = v_0.edge_0;
    float _S3 = v_0.edge_0.w;
    float _S4 = v_0.edge_0.y;
    int _S5;
    if(_S3 > _S4)
    {
        _S5 = int(1);
    }
    else
    {
        _S5 = int(-1);
    }
    float sign_0 = float(_S5);
    float2 from_0;
    float crossing_0;
    if((v_0.aliased_0) > 0.5f)
    {
        float2 middle_0 = cell_0 + 0.5f;
        float _S6 = max(_S4, _S3);
        float _S7 = middle_0.y;
        bool _S8;
        if((min(_S4, _S3)) < _S7)
        {
            _S8 = _S7 <= _S6;
        }
        else
        {
            _S8 = false;
        }
        if(_S8)
        {
            if((abs(_S3 - _S7)) < (abs(_S4 - _S7)))
            {
                from_0 = _S2.zw;
            }
            else
            {
                from_0 = _S2.xy;
            }
            if((from_0.x + (_S7 - from_0.y) * (_S2.z - _S2.x) / (_S3 - _S4)) < (middle_0.x))
            {
                crossing_0 = sign_0;
            }
            else
            {
                crossing_0 = 0.0f;
            }
        }
        else
        {
            crossing_0 = 0.0f;
        }
        return float4(crossing_0, 0.0f, 0.0f, 0.0f);
    }
    float _S9 = cell_0.y;
    float _S10 = max(min(_S4, _S3), _S9);
    float _S11 = min(max(_S4, _S3), _S9 + 1.0f);
    float height_0 = _S11 - _S10;
    if(height_0 <= 0.0f)
    {
        return float4(0.0f, 0.0f, 0.0f, 0.0f);
    }
    float dxdy_0 = (_S2.z - _S2.x) / (_S3 - _S4);
    if((abs(_S3 - _S10)) < (abs(_S4 - _S10)))
    {
        from_0 = _S2.zw;
    }
    else
    {
        from_0 = _S2.xy;
    }
    float near_0 = from_0.x - cell_0.x;
    float _S12 = from_0.y;
    float xa_0 = near_0 + (_S10 - _S12) * dxdy_0;
    float xb_0 = near_0 + (_S11 - _S12) * dxdy_0;
    float _S13 = min(xa_0, xb_0);
    float _S14 = max(xa_0, xb_0);
    if(_S14 <= 0.0f)
    {
        crossing_0 = 1.0f;
    }
    else
    {
        if(_S13 >= 1.0f)
        {
            crossing_0 = 0.0f;
        }
        else
        {
            float _S15 = _S14 - _S13;
            if(_S15 < 0.00390625f)
            {
                crossing_0 = saturate(1.0f - 0.5f * (xa_0 + xb_0));
            }
            else
            {
                crossing_0 = (rampIntegral_0(_S14) - rampIntegral_0(_S13)) / _S15;
            }
        }
    }
    return float4(sign_0 * height_0 * crossing_0, 0.0f, 0.0f, 0.0f);
}

