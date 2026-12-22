// Rewritten for Direct3D 11 by `cargo xtask shaders` (see its rewrite_hlsl).
#pragma pack_matrix(row_major)
#ifdef SLANG_HLSL_ENABLE_NVAPI
#include "nvHLSLExtns.h"
#endif

#ifndef __DXC_VERSION_MAJOR
// warning X3557: loop doesn't seem to do anything, forcing loop to unroll
#pragma warning(disable : 3557)
#endif

struct Uniforms_0
{
    float4 toClip_0;
    float4 map_0;
    float4 valid_0;
    float4 params_0;
    float4 extra_0;
    float4 mask_0;
    float4 geometry_0;
    float4 origin_0;
};

cbuffer uniforms_0 : register(b0)
{
    Uniforms_0 uniforms_0;
}
Texture2D<float4 > table_texture_0 : register(t1);

SamplerState table_sampler_0 : register(s1);

Texture2D<float4 > source_texture_0 : register(t0);

SamplerState source_sampler_0 : register(s0);

float fraction_0(float2 c_0)
{
    float2 _S1 = max(c_0 - uniforms_0.origin_0.xy, float2((int2)int(0)));
    float4 g_0 = uniforms_0.geometry_0;
    float _S2;
    if((uniforms_0.mask_0.x) < 1.5f)
    {
        float2 _S3 = g_0.xy;
        float2 ba_0 = g_0.zw - _S3;
        float l_0 = dot(ba_0, ba_0);
        if(l_0 > 0.0f)
        {
            _S2 = saturate(dot(_S1 - _S3, ba_0) / l_0);
        }
        else
        {
            _S2 = 0.0f;
        }
        return _S2;
    }
    float _S4 = g_0.z;
    if(_S4 > 0.0f)
    {
        _S2 = saturate(distance(_S1, g_0.xy) / _S4);
    }
    else
    {
        _S2 = 0.0f;
    }
    return _S2;
}

float4 tableLoad_0(Texture2D<float4 > from_texture_0, SamplerState from_sampler_0, int2 at_0)
{
    return from_texture_0.Load(int3(at_0, int(0)));
}

float intensity_0(float fraction_1)
{
    bool between_0;
    float result_0;
    int _S5 = int(uniforms_0.mask_0.z + 0.5f);
    int row_0 = int(uniforms_0.mask_0.y + 0.5f);
    float2 a_0 = tableLoad_0(table_texture_0, table_sampler_0, int2(int(0), row_0)).xy;
    if(fraction_1 <= (a_0.x))
    {
        return a_0.y;
    }
    float2 a_1 = a_0;
    int i_0 = int(1);
    for(;;)
    {
        if(i_0 < _S5)
        {
        }
        else
        {
            between_0 = false;
            result_0 = 0.0f;
            break;
        }
        float2 b_0 = tableLoad_0(table_texture_0, table_sampler_0, int2(i_0, row_0)).xy;
        float _S6 = a_1.x;
        if(fraction_1 >= _S6)
        {
            between_0 = fraction_1 <= (b_0.x);
        }
        else
        {
            between_0 = false;
        }
        if(between_0)
        {
            float _S7 = lerp(a_1.y, b_0.y, saturate((fraction_1 - _S6) / max(b_0.x - _S6, 9.9999997473787516e-05f)));
            between_0 = true;
            result_0 = _S7;
            break;
        }
        int i_1 = i_0 + int(1);
        a_1 = b_0;
        i_0 = i_1;
    }
    if(between_0)
    {
    }
    else
    {
        result_0 = a_1.y;
    }
    return result_0;
}

float4 content_0(float2 p_0)
{
    return source_texture_0.SampleLevel(source_sampler_0, (p_0 * uniforms_0.map_0.xy + uniforms_0.map_0.zw) * uniforms_0.extra_0.zw, 0.0f);
}

float gaussian_0(float x_0, float sigma_0)
{
    return exp(- (x_0 * x_0) / (2.0f * sigma_0 * sigma_0));
}

float4 progressive_0(float2 c_1)
{
    float4 sum_0;
    float2 axis_0;
    if((uniforms_0.params_0.z) > 0.5f)
    {
        axis_0 = float2(0.0f, 1.0f);
    }
    else
    {
        axis_0 = float2(1.0f, 0.0f);
    }
    float _S8 = dot(uniforms_0.valid_0.xy, axis_0);
    float _S9 = dot(uniforms_0.valid_0.zw, axis_0);
    int side_0;
    if((uniforms_0.params_0.y) > 2.5f)
    {
        side_0 = int(1);
    }
    else
    {
        side_0 = int(0);
    }
    float _S10 = float(side_0);
    float _S11 = uniforms_0.extra_0.x;
    float over_0;
    if((uniforms_0.mask_0.x) > 2.5f)
    {
        over_0 = table_texture_0.SampleLevel(table_sampler_0, c_1 * uniforms_0.origin_0.zw, 0.0f).w;
    }
    else
    {
        over_0 = intensity_0(fraction_0(c_1));
    }
    float radius_0 = uniforms_0.params_0.w * clamp(over_0, 0.0f, 1.0f);
    float r_0 = floor(radius_0);
    float4 sum_1 = content_0(c_1);
    if(r_0 < 1.0f)
    {
        return sum_1;
    }
    float _S12 = max(radius_0 / 2.0f, 1.0f);
    float i_2 = 1.0f;
    float weights_0 = 1.0f;
    float4 sum_2 = sum_1;
    for(;;)
    {
        if(i_2 < 150.0f)
        {
        }
        else
        {
            break;
        }
        if(i_2 >= r_0)
        {
            break;
        }
        float high1_0 = gaussian_0(i_2 + 1.0f, _S12);
        float w_0 = gaussian_0(i_2, _S12) + high1_0;
        float2 _S13 = axis_0 * ((i_2 + high1_0 / w_0) * _S11);
        side_0 = int(-1);
        sum_0 = sum_2;
        for(;;)
        {
            if(side_0 <= int(1))
            {
            }
            else
            {
                break;
            }
            float2 p_1 = c_1 + float(side_0) * _S13;
            float along_0 = dot(p_1, axis_0);
            float inside_0 = step(_S8, along_0) * (1.0f - step(_S9, along_0));
            float weights_1 = weights_0 + w_0 * max(inside_0, _S10);
            if(inside_0 > 0.0f)
            {
                sum_0 = sum_0 + w_0 * content_0(p_1);
            }
            side_0 = side_0 + int(2);
            weights_0 = weights_1;
        }
        i_2 = i_2 + 2.0f;
        sum_2 = sum_0;
    }
    float _S14 = gaussian_0(r_0, _S12) * ((r_0 - 2.0f * floor(r_0 / 2.0f)) * (1.0f - step(150.0f, r_0)));
    side_0 = int(-1);
    sum_0 = sum_2;
    for(;;)
    {
        if(side_0 <= int(1))
        {
        }
        else
        {
            break;
        }
        float2 p_2 = c_1 + float(side_0) * axis_0 * (r_0 * _S11);
        float along_1 = dot(p_2, axis_0);
        float inside_1 = step(_S8, along_1) * (1.0f - step(_S9, along_1));
        float weights_2 = weights_0 + _S14 * max(inside_1, _S10);
        if(inside_1 > 0.0f)
        {
            sum_0 = sum_0 + _S14 * content_0(p_2);
        }
        side_0 = side_0 + int(2);
        weights_0 = weights_2;
    }
    return sum_0 / weights_0;
}

float tiled_0(float t_0, float low_0, float high_0, int tile_0)
{
    float n_0 = high_0 - low_0;
    bool _S15;
    if(t_0 >= low_0)
    {
        _S15 = t_0 < high_0;
    }
    else
    {
        _S15 = false;
    }
    if(_S15)
    {
        return t_0;
    }
    if(tile_0 == int(0))
    {
        return clamp(t_0, low_0, high_0 - 1.0f);
    }
    if(tile_0 == int(1))
    {
        float _S16 = t_0 - low_0;
        return low_0 + (_S16 - n_0 * floor((_S16 + 0.5f) / n_0));
    }
    if(tile_0 == int(2))
    {
        float _S17 = t_0 - low_0;
        float _S18 = 2.0f * n_0;
        float m_0 = _S17 - _S18 * floor((_S17 + 0.5f) / _S18);
        float _S19;
        if(m_0 < n_0)
        {
            _S19 = m_0;
        }
        else
        {
            _S19 = _S18 - 1.0f - m_0;
        }
        return low_0 + _S19;
    }
    return -1.0f;
}

float4 fetch_0(float2 t_1)
{
    int tile_1 = int(uniforms_0.params_0.y + 0.5f);
    float x_1 = tiled_0(t_1.x, uniforms_0.valid_0.x, uniforms_0.valid_0.z, tile_1);
    float y_0 = tiled_0(t_1.y, uniforms_0.valid_0.y, uniforms_0.valid_0.w, tile_1);
    bool _S20;
    if(x_1 < 0.0f)
    {
        _S20 = true;
    }
    else
    {
        _S20 = y_0 < 0.0f;
    }
    if(_S20)
    {
        return float4(0.0f, 0.0f, 0.0f, 0.0f);
    }
    return source_texture_0.SampleLevel(source_sampler_0, (float2(x_1, y_0) + 0.5f) * uniforms_0.extra_0.zw, 0.0f);
}

struct Varyings_0
{
    float4 position_0 : SV_Position;
    float2 texel_0 : TEXEL;
};

float4 fs(Varyings_0 v_0) : SV_TARGET
{
    float2 t_2 = floor(v_0.texel_0);
    if(int(uniforms_0.params_0.x + 0.5f) == int(2))
    {
        return progressive_0(t_2 + 0.5f);
    }
    float2 first_0 = t_2 * uniforms_0.map_0.xy + uniforms_0.map_0.zw;
    int j_0;
    float4 sum_3;
    if(int(uniforms_0.params_0.x + 0.5f) == int(0))
    {
        int fx_0 = int(uniforms_0.map_0.x + 0.5f);
        int fy_0 = int(uniforms_0.map_0.y + 0.5f);
        float4 _S21 = float4(0.0f, 0.0f, 0.0f, 0.0f);
        j_0 = int(0);
        sum_3 = _S21;
        for(;;)
        {
            if(j_0 < fy_0)
            {
            }
            else
            {
                break;
            }
            int i_3 = int(0);
            for(;;)
            {
                if(i_3 < fx_0)
                {
                }
                else
                {
                    break;
                }
                float4 sum_4 = sum_3 + fetch_0(first_0 + float2(float(i_3), float(j_0)));
                i_3 = i_3 + int(1);
                sum_3 = sum_4;
            }
            j_0 = j_0 + int(1);
        }
        return sum_3 / float(fx_0 * fy_0);
    }
    float2 _S22;
    if((uniforms_0.params_0.z) > 0.5f)
    {
        _S22 = float2(0.0f, 1.0f);
    }
    else
    {
        _S22 = float2(1.0f, 0.0f);
    }
    float _S23 = uniforms_0.params_0.w;
    int _S24 = int(uniforms_0.extra_0.x + 0.5f);
    float4 _S25 = fetch_0(first_0);
    j_0 = int(1);
    sum_3 = _S25;
    float weights_3 = 1.0f;
    for(;;)
    {
        if(j_0 <= _S24)
        {
        }
        else
        {
            break;
        }
        float w_1 = exp(- float(j_0 * j_0) / (2.0f * _S23 * _S23));
        float2 _S26 = _S22 * float(j_0);
        float4 sum_5 = sum_3 + w_1 * (fetch_0(first_0 - _S26) + fetch_0(first_0 + _S26));
        float weights_4 = weights_3 + 2.0f * w_1;
        j_0 = j_0 + int(1);
        sum_3 = sum_5;
        weights_3 = weights_4;
    }
    return sum_3 / weights_3;
}

