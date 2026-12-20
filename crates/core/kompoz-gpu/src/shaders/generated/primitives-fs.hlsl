// Rewritten for Direct3D 11 by `cargo xtask shaders` (see its rewrite_hlsl).
#ifndef KOMPOZ_CONSTANT_0
#define KOMPOZ_CONSTANT_0 int(0x7ff)
#endif
#ifndef KOMPOZ_CONSTANT_1
#define KOMPOZ_CONSTANT_1 int(0x3f)
#endif
#ifndef KOMPOZ_CONSTANT_2
#define KOMPOZ_CONSTANT_2 int(1)
#endif
#ifndef KOMPOZ_CONSTANT_3
#define KOMPOZ_CONSTANT_3 int(1)
#endif
#ifndef KOMPOZ_CONSTANT_4
#define KOMPOZ_CONSTANT_4 int(-1)
#endif
#ifndef KOMPOZ_CONSTANT_5
#define KOMPOZ_CONSTANT_5 int(0x1ff)
#endif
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
    float4 texels_0;
    float4 blend_0;
    float4 origin_0;
};

cbuffer uniforms_0 : register(b0)
{
    Uniforms_0 uniforms_0;
}
Texture2D<float4 > texture0_texture_0 : register(t0);

SamplerState texture0_sampler_0 : register(s0);

Texture2D<float4 > texture3_texture_0 : register(t3);

SamplerState texture3_sampler_0 : register(s3);

Texture2D<float4 > texture2_texture_0 : register(t2);

SamplerState texture2_sampler_0 : register(s2);

Texture2D<float4 > texture5_texture_0 : register(t5);

SamplerState texture5_sampler_0 : register(s5);

Texture2D<float4 > texture1_texture_0 : register(t1);

SamplerState texture1_sampler_0 : register(s1);

Texture2D<float4 > texture4_texture_0 : register(t4);

SamplerState texture4_sampler_0 : register(s4);

bool drawn_0(int kind_0)
{
    return ((KOMPOZ_CONSTANT_0) & (int(1) << kind_0)) != int(0);
}

float sat_0(float3 c_0)
{
    float _S1 = c_0.x;
    float _S2 = c_0.y;
    float _S3 = c_0.z;
    return max(_S1, max(_S2, _S3)) - min(_S1, min(_S2, _S3));
}

float3 setSat_0(float3 c_1, float s_0)
{
    float _S4 = c_1.x;
    float _S5 = c_1.y;
    float _S6 = c_1.z;
    float _S7 = min(_S4, min(_S5, _S6));
    float _S8 = max(_S4, max(_S5, _S6));
    float3 _S9;
    if(_S8 > _S7)
    {
        _S9 = (c_1 - _S7) * s_0 / (_S8 - _S7);
    }
    else
    {
        _S9 = float3(0.0f, 0.0f, 0.0f);
    }
    return _S9;
}

float lum_0(float3 c_2)
{
    return dot(c_2, float3(0.30000001192092896f, 0.5899999737739563f, 0.10999999940395355f));
}

float3 clipColor_0(float3 c_3)
{
    float l_0 = lum_0(c_3);
    float _S10 = c_3.x;
    float _S11 = c_3.y;
    float _S12 = c_3.z;
    float _S13 = min(_S10, min(_S11, _S12));
    float _S14 = max(_S10, max(_S11, _S12));
    bool _S15;
    if(_S13 < 0.0f)
    {
        _S15 = (l_0 - _S13) > 0.0f;
    }
    else
    {
        _S15 = false;
    }
    float3 out_0;
    if(_S15)
    {
        out_0 = l_0 + (c_3 - l_0) * l_0 / (l_0 - _S13);
    }
    else
    {
        out_0 = c_3;
    }
    if(_S14 > 1.0f)
    {
        _S15 = (_S14 - l_0) > 0.0f;
    }
    else
    {
        _S15 = false;
    }
    if(_S15)
    {
        out_0 = l_0 + (out_0 - l_0) * (1.0f - l_0) / (_S14 - l_0);
    }
    return out_0;
}

float3 setLum_0(float3 c_4, float l_1)
{
    return clipColor_0(c_4 + (l_1 - lum_0(c_4)));
}

float hardLight_0(float s_1, float b_0)
{
    float _S16;
    if(s_1 <= 0.5f)
    {
        _S16 = b_0 * 2.0f * s_1;
    }
    else
    {
        float _S17 = 2.0f * s_1 - 1.0f;
        _S16 = b_0 + _S17 - b_0 * _S17;
    }
    return _S16;
}

float separable_0(int mode_0, float cs_0, float cb_0)
{
    float r_0;
    if(mode_0 == int(6))
    {
        r_0 = cs_0 * cb_0;
    }
    else
    {
        if(mode_0 == int(7))
        {
            r_0 = cs_0 + cb_0 - cs_0 * cb_0;
        }
        else
        {
            if(mode_0 == int(8))
            {
                r_0 = min(cs_0, cb_0);
            }
            else
            {
                if(mode_0 == int(9))
                {
                    r_0 = max(cs_0, cb_0);
                }
                else
                {
                    if(mode_0 == int(18))
                    {
                        r_0 = hardLight_0(cb_0, cs_0);
                    }
                    else
                    {
                        if(mode_0 == int(19))
                        {
                            if(cb_0 <= 0.0f)
                            {
                                r_0 = 0.0f;
                            }
                            else
                            {
                                if(cs_0 >= 1.0f)
                                {
                                    r_0 = 1.0f;
                                }
                                else
                                {
                                    r_0 = min(1.0f, cb_0 / (1.0f - cs_0));
                                }
                            }
                        }
                        else
                        {
                            if(mode_0 == int(20))
                            {
                                if(cb_0 >= 1.0f)
                                {
                                    r_0 = 1.0f;
                                }
                                else
                                {
                                    if(cs_0 <= 0.0f)
                                    {
                                        r_0 = 0.0f;
                                    }
                                    else
                                    {
                                        r_0 = 1.0f - min(1.0f, (1.0f - cb_0) / cs_0);
                                    }
                                }
                            }
                            else
                            {
                                if(mode_0 == int(21))
                                {
                                    r_0 = hardLight_0(cs_0, cb_0);
                                }
                                else
                                {
                                    if(mode_0 == int(22))
                                    {
                                        if(cb_0 <= 0.25f)
                                        {
                                            r_0 = ((16.0f * cb_0 - 12.0f) * cb_0 + 4.0f) * cb_0;
                                        }
                                        else
                                        {
                                            r_0 = sqrt(cb_0);
                                        }
                                        if(cs_0 <= 0.5f)
                                        {
                                            r_0 = cb_0 - (1.0f - 2.0f * cs_0) * cb_0 * (1.0f - cb_0);
                                        }
                                        else
                                        {
                                            r_0 = cb_0 + (2.0f * cs_0 - 1.0f) * (r_0 - cb_0);
                                        }
                                    }
                                    else
                                    {
                                        if(mode_0 == int(23))
                                        {
                                            r_0 = abs(cs_0 - cb_0);
                                        }
                                        else
                                        {
                                            if(mode_0 == int(24))
                                            {
                                                r_0 = cs_0 + cb_0 - 2.0f * cs_0 * cb_0;
                                            }
                                            else
                                            {
                                                r_0 = cs_0;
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
    return r_0;
}

float4 blendColors_0(float4 s_2, float4 d_0, int mode_1)
{
    float sa_0 = s_2.w;
    float da_0 = d_0.w;
    float3 cs_1;
    if(sa_0 > 0.0f)
    {
        cs_1 = s_2.xyz / sa_0;
    }
    else
    {
        cs_1 = float3(0.0f, 0.0f, 0.0f);
    }
    float3 cb_1;
    if(da_0 > 0.0f)
    {
        cb_1 = d_0.xyz / da_0;
    }
    else
    {
        cb_1 = float3(0.0f, 0.0f, 0.0f);
    }
    float fs_0;
    float fd_0;
    if(mode_1 == int(11))
    {
        fs_0 = 0.0f;
        fd_0 = 0.0f;
    }
    else
    {
        if(mode_1 == int(0))
        {
            fs_0 = 1.0f;
            fd_0 = 0.0f;
        }
        else
        {
            if(mode_1 == int(12))
            {
                fs_0 = 0.0f;
                fd_0 = 1.0f;
            }
            else
            {
                if(mode_1 == int(1))
                {
                    float _S18 = 1.0f - sa_0;
                    fs_0 = 1.0f;
                    fd_0 = _S18;
                }
                else
                {
                    if(mode_1 == int(13))
                    {
                        fs_0 = 1.0f - da_0;
                        fd_0 = 1.0f;
                    }
                    else
                    {
                        if(mode_1 == int(2))
                        {
                            fs_0 = da_0;
                            fd_0 = 0.0f;
                        }
                        else
                        {
                            if(mode_1 == int(4))
                            {
                                fs_0 = 0.0f;
                                fd_0 = sa_0;
                            }
                            else
                            {
                                if(mode_1 == int(14))
                                {
                                    fs_0 = 1.0f - da_0;
                                    fd_0 = 0.0f;
                                }
                                else
                                {
                                    if(mode_1 == int(15))
                                    {
                                        float _S19 = 1.0f - sa_0;
                                        fs_0 = 0.0f;
                                        fd_0 = _S19;
                                    }
                                    else
                                    {
                                        if(mode_1 == int(3))
                                        {
                                            float _S20 = 1.0f - sa_0;
                                            fs_0 = da_0;
                                            fd_0 = _S20;
                                        }
                                        else
                                        {
                                            if(mode_1 == int(16))
                                            {
                                                fs_0 = 1.0f - da_0;
                                                fd_0 = sa_0;
                                            }
                                            else
                                            {
                                                if(mode_1 == int(17))
                                                {
                                                    float _S21 = 1.0f - sa_0;
                                                    fs_0 = 1.0f - da_0;
                                                    fd_0 = _S21;
                                                }
                                                else
                                                {
                                                    fs_0 = -1.0f;
                                                    fd_0 = 0.0f;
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
    float4 out_1;
    if(fs_0 >= 0.0f)
    {
        out_1 = s_2 * fs_0 + d_0 * fd_0;
    }
    else
    {
        if(mode_1 == int(10))
        {
            out_1 = min(s_2 + d_0, float4(1.0f, 1.0f, 1.0f, 1.0f));
        }
        else
        {
            if(mode_1 == int(5))
            {
                out_1 = s_2 * d_0;
            }
            else
            {
                float3 b_1;
                if(mode_1 == int(25))
                {
                    b_1 = setLum_0(setSat_0(cs_1, sat_0(cb_1)), lum_0(cb_1));
                }
                else
                {
                    if(mode_1 == int(26))
                    {
                        b_1 = setLum_0(setSat_0(cb_1, sat_0(cs_1)), lum_0(cb_1));
                    }
                    else
                    {
                        if(mode_1 == int(27))
                        {
                            b_1 = setLum_0(cs_1, lum_0(cb_1));
                        }
                        else
                        {
                            if(mode_1 == int(28))
                            {
                                b_1 = setLum_0(cb_1, lum_0(cs_1));
                            }
                            else
                            {
                                b_1 = float3(separable_0(mode_1, cs_1.x, cb_1.x), separable_0(mode_1, cs_1.y, cb_1.y), separable_0(mode_1, cs_1.z, cb_1.z));
                            }
                        }
                    }
                }
                float _S22 = sa_0 * da_0;
                out_1 = float4(s_2.xyz * (1.0f - da_0) + d_0.xyz * (1.0f - sa_0) + _S22 * b_1, sa_0 + da_0 - _S22);
            }
        }
    }
    return out_1;
}

float4 finish_0(float4 src_0, float cover_0, float2 pixel_0)
{
    int how_0;
    if((KOMPOZ_CONSTANT_4) >= int(0))
    {
        how_0 = KOMPOZ_CONSTANT_4;
    }
    else
    {
        how_0 = int(uniforms_0.blend_0.y + 0.5f);
    }
    float4 _S23 = src_0 * cover_0;
    float4 out_2;
    if(how_0 == int(1))
    {
        out_2 = lerp(float4(1.0f, 1.0f, 1.0f, 1.0f), src_0, (float4)cover_0);
    }
    else
    {
        if(how_0 == int(2))
        {
            out_2 = float4(0.0f, 0.0f, 0.0f, lerp(1.0f, src_0.w, cover_0));
        }
        else
        {
            if(how_0 == int(3))
            {
                out_2 = float4(0.0f, 0.0f, 0.0f, cover_0);
            }
            else
            {
                if(how_0 == int(4))
                {
                    float4 _S24 = texture3_texture_0.SampleLevel(texture3_sampler_0, pixel_0 * uniforms_0.blend_0.zw, 0.0f);
                    out_2 = lerp(_S24, blendColors_0(src_0, _S24, int(uniforms_0.blend_0.x + 0.5f)), (float4)cover_0);
                }
                else
                {
                    out_2 = _S23;
                }
            }
        }
    }
    return out_2;
}

bool paints_0(int paint_0)
{
    return ((KOMPOZ_CONSTANT_1) & (int(1) << paint_0)) != int(0);
}

float tableWidth_0()
{
    return round(1.0f / uniforms_0.texels_0.z);
}

float4 tableLoad_0(Texture2D<float4 > table_texture_0, SamplerState table_sampler_0, int2 at_0)
{
    return table_texture_0.Load(int3(at_0, int(0)));
}

float4 tableTexel_0(float x_0, float row_0)
{
    return tableLoad_0(texture2_texture_0, texture2_sampler_0, int2(int(x_0 + 0.5f), int(row_0 + 0.5f)));
}

float4 paintOne_0(float2 p_0, float2 gx_0, float2 gy_0, float4 color_0, float4 paint_1, float4 g_0, bool second_0)
{
    int kind_1 = int(paint_1.x + 0.5f);
    bool found_0;
    if(kind_1 == int(0))
    {
        found_0 = true;
    }
    else
    {
        found_0 = ((KOMPOZ_CONSTANT_1) & int(-2)) == int(0);
    }
    if(found_0)
    {
        return color_0;
    }
    int bits_0 = int(paint_1.y + 0.5f);
    float row_1 = paint_1.w;
    float2 _S25;
    float2 _S26;
    float2 _S27;
    if((bits_0 & int(8)) != int(0))
    {
        float3 h_0 = float3(p_0, 1.0f);
        float last_0 = tableWidth_0() - 1.0f;
        float3 r0_0 = tableTexel_0(last_0 - 2.0f, row_1).xyz;
        float3 r1_0 = tableTexel_0(last_0 - 1.0f, row_1).xyz;
        float3 r2_0 = tableTexel_0(last_0, row_1).xyz;
        float _S28 = dot(r2_0, h_0);
        float2 _S29 = float2(dot(r0_0, h_0), dot(r1_0, h_0)) / _S28;
        float2 _S30 = r2_0.xy;
        float2 jx_0 = (r0_0.xy - _S29.x * _S30) / _S28;
        float2 jy_0 = (r1_0.xy - _S29.y * _S30) / _S28;
        float2 _S31 = float2(dot(jx_0, gx_0), dot(jy_0, gx_0));
        float2 _S32 = float2(dot(jx_0, gy_0), dot(jy_0, gy_0));
        _S25 = _S29;
        _S26 = _S31;
        _S27 = _S32;
    }
    else
    {
        _S25 = p_0;
        _S26 = gx_0;
        _S27 = gy_0;
    }
    if(paints_0(int(4)))
    {
        found_0 = kind_1 == int(4);
    }
    else
    {
        found_0 = false;
    }
    float t_0;
    float before_0;
    float4 texel_0;
    if(found_0)
    {
        if(second_0)
        {
            texel_0 = texture5_texture_0.SampleGrad(texture5_sampler_0, _S25, _S26, _S27);
        }
        else
        {
            texel_0 = texture1_texture_0.SampleGrad(texture1_sampler_0, _S25, _S26, _S27);
        }
        if((bits_0 & int(48)) != int(0))
        {
            float2 size_0;
            if(second_0)
            {
                texture5_texture_0.GetDimensions(size_0[0], size_0[1]);
            }
            else
            {
                texture1_texture_0.GetDimensions(size_0[0], size_0[1]);
            }
            float2 at_1 = _S25 * size_0;
            float2 fade_0 = saturate(1.0f - abs(at_1 - clamp(at_1, (float2)0.5f, size_0 - 0.5f)));
            if((bits_0 & int(16)) != int(0))
            {
                t_0 = fade_0.x;
            }
            else
            {
                t_0 = 1.0f;
            }
            if((bits_0 & int(32)) != int(0))
            {
                before_0 = fade_0.y;
            }
            else
            {
                before_0 = 1.0f;
            }
            texel_0 = texel_0 * (t_0 * before_0);
        }
        return texel_0 * color_0.w;
    }
    if(!paints_0(int(1)))
    {
        found_0 = !paints_0(int(2));
    }
    else
    {
        found_0 = false;
    }
    if(found_0)
    {
        found_0 = !paints_0(int(3));
    }
    else
    {
        found_0 = false;
    }
    if(found_0)
    {
        return color_0;
    }
    if(kind_1 == int(1))
    {
        float2 _S33 = g_0.xy;
        float2 d_1 = g_0.zw - _S33;
        float len2_0 = dot(d_1, d_1);
        if(len2_0 > 0.0f)
        {
            t_0 = dot(_S25 - _S33, d_1) / len2_0;
        }
        else
        {
            t_0 = 0.0f;
        }
    }
    else
    {
        if(kind_1 == int(2))
        {
            float _S34 = g_0.z;
            if(_S34 > 0.0f)
            {
                t_0 = length(_S25 - g_0.xy) / _S34;
            }
            else
            {
                t_0 = 0.0f;
            }
        }
        else
        {
            float a_0 = atan2(_S25.y - g_0.y, _S25.x - g_0.x);
            if(a_0 < 0.0f)
            {
                t_0 = a_0 + 6.2831854820251465f;
            }
            else
            {
                t_0 = a_0;
            }
            t_0 = t_0 / 6.2831854820251465f;
        }
    }
    int tile_0 = bits_0 & int(7);
    bool _S35 = tile_0 == int(3);
    if(_S35)
    {
        if(t_0 < 0.0f)
        {
            found_0 = true;
        }
        else
        {
            found_0 = t_0 > 1.0f;
        }
    }
    else
    {
        found_0 = false;
    }
    int i_0;
    if(found_0)
    {
        i_0 = int(0);
    }
    else
    {
        i_0 = int(1);
    }
    float shown_0 = float(i_0);
    if(tile_0 == int(0))
    {
        found_0 = true;
    }
    else
    {
        found_0 = _S35;
    }
    if(found_0)
    {
        t_0 = saturate(t_0);
    }
    else
    {
        if(tile_0 == int(1))
        {
            t_0 = t_0 - floor(t_0);
        }
        else
        {
            float _S36 = abs(t_0);
            float t_1 = _S36 - 2.0f * floor(_S36 / 2.0f);
            if(t_1 > 1.0f)
            {
                t_0 = 2.0f - t_1;
            }
            else
            {
                t_0 = t_1;
            }
        }
    }
    int _S37 = int(paint_1.z + 0.5f);
    float4 previous_0 = tableTexel_0(0.0f, row_1);
    float before_1 = tableTexel_0(1.0f, row_1).x;
    found_0 = t_0 <= before_1;
    before_0 = before_1;
    texel_0 = previous_0;
    float4 straight_0 = previous_0;
    i_0 = int(1);
    for(;;)
    {
        if(i_0 < _S37)
        {
        }
        else
        {
            break;
        }
        float _S38 = float(i_0) * 2.0f;
        float4 next_0 = tableTexel_0(_S38, row_1);
        float offset_0 = tableTexel_0(_S38 + 1.0f, row_1).x;
        bool _S39;
        if(!found_0)
        {
            _S39 = t_0 <= offset_0;
        }
        else
        {
            _S39 = false;
        }
        if(_S39)
        {
            float span_0 = offset_0 - before_0;
            float _S40;
            if(span_0 > 0.0f)
            {
                _S40 = (t_0 - before_0) / span_0;
            }
            else
            {
                _S40 = 1.0f;
            }
            float4 _S41 = lerp(texel_0, next_0, (float4)_S40);
            found_0 = true;
            straight_0 = _S41;
        }
        int i_1 = i_0 + int(1);
        before_0 = offset_0;
        texel_0 = next_0;
        i_0 = i_1;
    }
    if(found_0)
    {
    }
    else
    {
        straight_0 = texel_0;
    }
    float _S42 = straight_0.w;
    return float4(straight_0.xyz * _S42, _S42) * color_0.w * shown_0;
}

float4 paintAt_0(float2 p_1, float2 gx_1, float2 gy_1, float4 color_1, float4 paint_2, float4 g_1)
{
    bool _S43;
    if(!paints_0(int(5)))
    {
        _S43 = true;
    }
    else
    {
        _S43 = int(paint_2.x + 0.5f) != int(5);
    }
    if(_S43)
    {
        return paintOne_0(p_1, gx_1, gy_1, color_1, paint_2, g_1, false);
    }
    float4  texel_1[5];
    int i_2 = int(0);
    for(;;)
    {
        if(i_2 < int(5))
        {
        }
        else
        {
            break;
        }
        texel_1[i_2] = tableTexel_0(float(i_2), paint_2.w);
        i_2 = i_2 + int(1);
    }
    float4 one_0 = float4(1.0f, 1.0f, 1.0f, 1.0f);
    return blendColors_0(paintOne_0(p_1, gx_1, gy_1, one_0, texel_1[2], texel_1[3], true), paintOne_0(p_1, gx_1, gy_1, one_0, texel_1[0], texel_1[1], false), int(texel_1[4].x + 0.5f)) * color_1.w;
}

float edgeCoverage_0(float d_2, float2 g_2)
{
    float _S44 = max(length(g_2), 9.99999997475242708e-07f);
    float2 n_0 = abs(g_2) / _S44;
    float _S45 = n_0.x;
    float _S46 = n_0.y;
    float _S47 = max(_S45, _S46);
    float _S48 = min(_S45, _S46);
    float _S49 = _S47 + _S48;
    float u_0 = clamp(0.5f * _S49 - d_2 / _S44, 0.0f, _S49);
    float _S50 = max(2.0f * _S47 * _S48, 9.999999960041972e-13f);
    float _S51;
    if(u_0 <= _S48)
    {
        _S51 = u_0 * u_0 / _S50;
    }
    else
    {
        if(u_0 <= _S47)
        {
            _S51 = (u_0 - 0.5f * _S48) / _S47;
        }
        else
        {
            float _S52 = _S49 - u_0;
            _S51 = 1.0f - _S52 * _S52 / _S50;
        }
    }
    return _S51;
}

float2 pixelSteps_0(float2 n_1, float2 dx_0, float2 dy_0)
{
    return float2(dot(dx_0, n_1), dot(dy_0, n_1));
}

float roundRectCoverage_0(float2 p_2, float4 rect_0, float4 radii_0, float2 dx_1, float2 dy_1)
{
    float _S53 = dx_1.x;
    float _S54 = dy_1.x;
    float _S55 = dx_1.y;
    float _S56 = dy_1.y;
    float2 _S57 = rect_0.xy;
    float2 _S58 = rect_0.zw;
    float2 _S59 = min(p_2 - _S57, _S58 - p_2);
    float _S60 = radii_0.x;
    float _S61 = radii_0.y;
    float _S62 = radii_0.z;
    float _S63 = radii_0.w;
    float _S64 = max(max(_S60, _S61), max(_S62, _S63));
    bool _S65;
    if(all(_S59 >= (0.5f * float2(abs(_S53) + abs(_S54), abs(_S55) + abs(_S56)))))
    {
        if((_S59.x) >= _S64)
        {
            _S65 = true;
        }
        else
        {
            _S65 = (_S59.y) >= _S64;
        }
    }
    else
    {
        _S65 = false;
    }
    if(_S65)
    {
        return 1.0f;
    }
    float2 gx_2 = float2(_S53, _S54);
    float2 gy_2 = float2(_S55, _S56);
    float _S66 = p_2.x;
    float _S67 = p_2.y;
    float straight_1 = saturate(edgeCoverage_0(rect_0.x - _S66, - gx_2) + edgeCoverage_0(_S66 - rect_0.z, gx_2) - 1.0f) * saturate(edgeCoverage_0(rect_0.y - _S67, - gy_2) + edgeCoverage_0(_S67 - rect_0.w, gy_2) - 1.0f);
    float2 halfSize_0 = (_S58 - _S57) * 0.5f;
    float2 q_0 = p_2 - (_S57 + _S58) * 0.5f;
    bool _S68 = (q_0.x) < 0.0f;
    float r_1;
    if(_S68)
    {
        if((q_0.y) < 0.0f)
        {
            r_1 = _S60;
        }
        else
        {
            r_1 = _S63;
        }
    }
    else
    {
        if((q_0.y) < 0.0f)
        {
            r_1 = _S61;
        }
        else
        {
            r_1 = _S62;
        }
    }
    float2 corner_0 = abs(q_0) - halfSize_0 + r_1;
    float len_0 = length(corner_0);
    float2 _S69;
    if(len_0 > 0.0f)
    {
        _S69 = corner_0 / len_0;
    }
    else
    {
        _S69 = float2(0.70709997415542603f, 0.70709997415542603f);
    }
    int _S70;
    if(_S68)
    {
        _S70 = int(-1);
    }
    else
    {
        _S70 = int(1);
    }
    float _S71 = float(_S70);
    if((q_0.y) < 0.0f)
    {
        _S70 = int(-1);
    }
    else
    {
        _S70 = int(1);
    }
    float curved_0 = edgeCoverage_0(len_0 - r_1, pixelSteps_0(_S69 * float2(_S71, float(_S70)), dx_1, dy_1));
    if(r_1 > 0.0f)
    {
        _S65 = (corner_0.x) > 0.0f;
    }
    else
    {
        _S65 = false;
    }
    if(_S65)
    {
        _S65 = (corner_0.y) > 0.0f;
    }
    else
    {
        _S65 = false;
    }
    if(_S65)
    {
        r_1 = min(curved_0, straight_1);
    }
    else
    {
        r_1 = straight_1;
    }
    return r_1;
}

float4 arcCap_0(float2 q_1, float radius_0, float halfSize_1, float start_0, float sweep_0, bool roundCaps_0)
{
    float aperture_0 = abs(sweep_0) * 0.5f;
    float4 _S72 = float4(0.0f, 1.0f, 0.0f, 0.0f);
    float _S73 = - (start_0 + sweep_0 * 0.5f);
    float c_5 = cos(_S73);
    float s_3 = sin(_S73);
    float _S74 = q_1.x;
    float _S75 = q_1.y;
    float _S76 = s_3 * _S74 + c_5 * _S75;
    float2 p_3 = float2(c_5 * _S74 - s_3 * _S75, _S76);
    int _S77;
    if(_S76 < 0.0f)
    {
        _S77 = int(-1);
    }
    else
    {
        _S77 = int(1);
    }
    float mirror_0 = float(_S77);
    p_3[1] = abs(p_3.y);
    float _S78 = cos(aperture_0);
    float _S79 = sin(aperture_0);
    float2 end_0 = float2(_S78, _S79);
    bool _S80;
    if(aperture_0 < 3.1415901184082031f)
    {
        _S80 = (atan2(p_3.y, p_3.x)) > aperture_0;
    }
    else
    {
        _S80 = false;
    }
    float4 field_0;
    if(_S80)
    {
        float2 v_0 = p_3 - end_0 * radius_0;
        float2 outward_0 = float2(- _S79, _S78);
        float2 n_2 = outward_0;
        float d_3;
        float2 _S81;
        if(roundCaps_0)
        {
            float l_2 = length(v_0);
            float _S82 = l_2 - halfSize_1;
            if(l_2 > 0.0f)
            {
                _S81 = v_0 / l_2;
            }
            else
            {
                _S81 = outward_0;
            }
            n_2 = _S81;
            d_3 = _S82;
        }
        else
        {
            float along_0 = dot(v_0, outward_0);
            float toward_0 = dot(v_0, end_0);
            float across_0 = abs(toward_0) - halfSize_1;
            float _S83 = max(along_0, 0.0f);
            float _S84 = max(across_0, 0.0f);
            float l_3 = length(float2(_S83, _S84));
            bool _S85 = across_0 <= 0.0f;
            if(_S85)
            {
                d_3 = along_0;
            }
            else
            {
                d_3 = l_3;
            }
            if(_S85)
            {
                _S80 = true;
            }
            else
            {
                _S80 = l_3 <= 0.0f;
            }
            if(_S80)
            {
                _S81 = outward_0;
            }
            else
            {
                float2 _S86 = outward_0 * _S83;
                if(toward_0 < 0.0f)
                {
                    _S77 = int(-1);
                }
                else
                {
                    _S77 = int(1);
                }
                _S81 = (_S86 + end_0 * float(_S77) * _S84) / l_3;
            }
            n_2 = _S81;
        }
        n_2[1] = n_2[1] * mirror_0;
        field_0 = float4(d_3, c_5 * n_2.x + s_3 * n_2.y, - s_3 * n_2.x + c_5 * n_2.y, 1.0f);
    }
    else
    {
        field_0 = _S72;
    }
    return field_0;
}

float2 erf2_0(float2 x_1)
{
    float2 _S87 = float2(sign(x_1));
    float2 a_1 = abs(x_1);
    float2 _S88 = 1.0f + (0.27839300036430359f + (0.23038899898529053f + 0.07810799777507782f * (a_1 * a_1)) * a_1) * a_1;
    float2 _S89 = _S88 * _S88;
    return _S87 - _S87 / (_S89 * _S89);
}

float gaussian_0(float x_2, float sigma_0)
{
    return exp(- (x_2 * x_2) / (2.0f * sigma_0 * sigma_0)) / (sqrt(6.2831854820251465f) * sigma_0);
}

float blurredRoundRect_0(float2 p_4, float4 rect_1, float4 radii_1, float sigma_1)
{
    float2 _S90 = rect_1.xy;
    float2 _S91 = rect_1.zw;
    float2 halfSize_2 = (_S91 - _S90) * 0.5f;
    float2 q_2 = p_4 - (_S90 + _S91) * 0.5f;
    float _S92 = q_2.x;
    float _S93;
    if(_S92 < 0.0f)
    {
        if((q_2.y) < 0.0f)
        {
            _S93 = radii_1.x;
        }
        else
        {
            _S93 = radii_1.w;
        }
    }
    else
    {
        if((q_2.y) < 0.0f)
        {
            _S93 = radii_1.y;
        }
        else
        {
            _S93 = radii_1.z;
        }
    }
    float _S94 = q_2.y;
    float _S95 = halfSize_2.y;
    float low_0 = _S94 - _S95;
    float high_0 = _S94 + _S95;
    float start_1 = clamp(-3.0f * sigma_1, low_0, high_0);
    float step_0 = (clamp(3.0f * sigma_1, low_0, high_0) - start_1) / 4.0f;
    float _S96 = start_1 + step_0 * 0.5f;
    int i_3 = int(0);
    float y_0 = _S96;
    float value_0 = 0.0f;
    for(;;)
    {
        if(i_3 < int(4))
        {
        }
        else
        {
            break;
        }
        float _S97 = min(_S95 - _S93 - abs(_S94 - y_0), 0.0f);
        float curved_1 = halfSize_2.x - _S93 + sqrt(max(0.0f, _S93 * _S93 - _S97 * _S97));
        float2 integral_0 = 0.5f + 0.5f * erf2_0((_S92 + float2(- curved_1, curved_1)) * (sqrt(0.5f) / sigma_1));
        float value_1 = value_0 + (integral_0.y - integral_0.x) * gaussian_0(y_0, sigma_1) * step_0;
        float y_1 = y_0 + step_0;
        i_3 = i_3 + int(1);
        y_0 = y_1;
        value_0 = value_1;
    }
    return value_0;
}

float4 levelLoad_0(Texture2D<float4 > t_texture_0, SamplerState t_sampler_0, int2 at_2, int level_0)
{
    return t_texture_0.Load(int3(at_2, level_0));
}

float4 texelOf_0(int2 at_3, int level_1, int2 size_1)
{
    return levelLoad_0(texture0_texture_0, texture0_sampler_0, clamp(at_3, int2(int(0), int(0)), size_1 - int(1)), level_1);
}

float mitchell_0(float x_3)
{
    float _S98 = abs(x_3);
    float _S99;
    if(_S98 < 1.0f)
    {
        _S99 = (7.0f * _S98 * _S98 * _S98 - 12.0f * _S98 * _S98 + 5.3333334922790527f) / 6.0f;
    }
    else
    {
        if(_S98 < 2.0f)
        {
            _S99 = (-2.3333332538604736f * _S98 * _S98 * _S98 + 12.0f * _S98 * _S98 - 20.0f * _S98 + 10.666666984558105f) / 6.0f;
        }
        else
        {
            _S99 = 0.0f;
        }
    }
    return _S99;
}

float4 texelsAt_0(float2 g_3, float2 offset_1, int quality_0, float2 gx_3, float2 gy_3)
{
    uint w0_0;
    uint h0_0;
    uint levels_0;
    texture0_texture_0.GetDimensions(0U, w0_0, h0_0, levels_0);
    if(quality_0 == int(2))
    {
        return texelOf_0(int2(floor(g_3) - offset_1), int(0), int2(int(w0_0), int(h0_0)));
    }
    int j_0;
    if(quality_0 == int(1))
    {
        float2 t_2 = g_3 - 0.5f;
        float2 base_0 = floor(t_2);
        float2 _S100 = t_2 - base_0;
        float4 sum_0 = float4((int4)int(0));
        j_0 = int(-1);
        for(;;)
        {
            if(j_0 <= int(2))
            {
            }
            else
            {
                break;
            }
            float _S101 = float(j_0);
            float _S102 = mitchell_0(_S101 - _S100.y);
            int i_4 = int(-1);
            for(;;)
            {
                if(i_4 <= int(2))
                {
                }
                else
                {
                    break;
                }
                float _S103 = float(i_4);
                sum_0 = sum_0 + texelOf_0(int2(base_0 + float2(_S103, _S101) - offset_1), int(0), int2(int(w0_0), int(h0_0))) * (mitchell_0(_S103 - _S100.x) * _S102);
                i_4 = i_4 + int(1);
            }
            j_0 = j_0 + int(1);
        }
        sum_0[3] = saturate(sum_0.w);
        return float4(clamp(sum_0.xyz, float3((int3)int(0)), (float3)sum_0.w), sum_0.w);
    }
    if(quality_0 == int(3))
    {
        j_0 = clamp(int(floor(log2(max(max(length(gx_3), length(gy_3)), 9.99999993922529029e-09f)) + 0.5f)), int(0), min(int(4), int(levels_0) - int(1)));
    }
    else
    {
        j_0 = int(0);
    }
    float scale_0 = 1.0f / float(int(1) << j_0);
    int2 _S104 = int2(int(1), int(1));
    int2 _S105 = max(int2(int(w0_0 >> j_0), int(h0_0 >> j_0)), _S104);
    float2 t_3 = g_3 * scale_0 - 0.5f;
    float2 base_1 = floor(t_3);
    float2 f_0 = t_3 - base_1;
    int2 _S106 = int2(base_1 - offset_1 * scale_0);
    float4 _S107 = (float4)f_0.x;
    return lerp(lerp(texelOf_0(_S106, j_0, _S105), texelOf_0(_S106 + int2(int(1), int(0)), j_0, _S105), _S107), lerp(texelOf_0(_S106 + int2(int(0), int(1)), j_0, _S105), texelOf_0(_S106 + _S104, j_0, _S105), _S107), (float4)f_0.y);
}

struct Varyings_0
{
    float4 position_0 : SV_Position;
    float2 local_0 : LOCAL;
    float w_0 : DEPTH_W;
    float2 texcoord_0 : TEXCOORD;
    float4 vertexColor_0 : VERTEXCOLOR;
    nointerpolation float4 shape_0 : SHAPE;
    nointerpolation float4 radii_2 : RADII;
    nointerpolation float4 color_2 : COLOR;
    nointerpolation float4 params_0 : PARAMS;
    nointerpolation float4 uv_0 : UV;
    nointerpolation float2 kindFlags_0 : KIND;
    nointerpolation float4 paint_3 : PAINT;
    nointerpolation float4 gradient_0 : GRADIENT;
    nointerpolation float4 filter_0 : FILTER;
    nointerpolation float4 steps_0 : STEPS;
    nointerpolation float2 move_0 : MOVE;
    float4 inside_0 : INSIDE;
};

float4 texelsInSource_0(float2 g_4, Varyings_0 v_1, float2 dx_2, float2 dy_2)
{
    float2 across_1 = (v_1.uv_0.zw - v_1.uv_0.xy) / (v_1.shape_0.zw - v_1.shape_0.xy);
    return texelsAt_0(g_4, v_1.params_0.zw, int(v_1.params_0.y + 0.5f), across_1 * dx_2, across_1 * dy_2);
}

float4 cubicSample_0(float2 uv_1, float2 size_2)
{
    float2 t_4 = uv_1 * size_2 - 0.5f;
    float2 base_2 = floor(t_4);
    float2 _S108 = t_4 - base_2;
    float4 sum_1 = float4((int4)int(0));
    int j_1 = int(-1);
    for(;;)
    {
        if(j_1 <= int(2))
        {
        }
        else
        {
            break;
        }
        float _S109 = float(j_1);
        float _S110 = mitchell_0(_S109 - _S108.y);
        int i_5 = int(-1);
        for(;;)
        {
            if(i_5 <= int(2))
            {
            }
            else
            {
                break;
            }
            float _S111 = float(i_5);
            sum_1 = sum_1 + texture0_texture_0.SampleLevel(texture0_sampler_0, (base_2 + float2(_S111, _S109) + 0.5f) / size_2, 0.0f) * (mitchell_0(_S111 - _S108.x) * _S110);
            i_5 = i_5 + int(1);
        }
        j_1 = j_1 + int(1);
    }
    sum_1[3] = saturate(sum_1.w);
    return float4(clamp(sum_1.xyz, float3((int3)int(0)), (float3)sum_1.w), sum_1.w);
}

void uvSteps_0(Varyings_0 v_2, inout float2 tx_0, inout float2 ty_0)
{
    if(((KOMPOZ_CONSTANT_5) & int(32)) == int(0))
    {
        float2 across_2 = (v_2.uv_0.zw - v_2.uv_0.xy) / (v_2.shape_0.zw - v_2.shape_0.xy);
        tx_0 = across_2 * v_2.steps_0.xy;
        ty_0 = across_2 * v_2.steps_0.zw;
    }
    return;
}

float4 sampleAt_0(float2 uv_2, Varyings_0 v_3, float2 tx_1, float2 ty_1)
{
    float2 _S112 = tx_1;
    float2 _S113 = ty_1;
    uvSteps_0(v_3, _S112, _S113);
    return texture0_texture_0.SampleGrad(texture0_sampler_0, uv_2, _S112, _S113);
}

float3 srgbLight_0(float3 c_6)
{
    float3 a_2 = abs(c_6);
    return float3(sign(c_6)) * (a_2 <= 0.040449999272823334f ? a_2 / 12.920000076293945f : pow((max(a_2, (float3)0.040449999272823334f) + 0.054999999701976776f) / 1.0549999475479126f, (float3)2.4000000953674316f));
}

float3 srgbCurve_0(float3 c_7)
{
    float3 a_3 = abs(c_7);
    return float3(sign(c_7)) * (a_3 <= 0.0031308000907301903f ? a_3 * 12.920000076293945f : 1.0549999475479126f * pow(max(a_3, (float3)0.0031308000907301903f), (float3)0.4166666567325592f) - 0.054999999701976776f);
}

float4 imageColors_0(float4 texel_2, float row_2)
{
    float _S114 = texel_2.w;
    if(_S114 <= 0.0f)
    {
        return texel_2;
    }
    float3 light_0 = srgbLight_0(texel_2.xyz / _S114);
    float4 r_2 = tableTexel_0(0.0f, row_2);
    float3 color_3 = srgbCurve_0(float3(dot(r_2.xyz, light_0), dot(tableTexel_0(1.0f, row_2).xyz, light_0), dot(tableTexel_0(2.0f, row_2).xyz, light_0)));
    float3 color_4;
    if((r_2.w) < 0.5f)
    {
        color_4 = saturate(color_3);
    }
    else
    {
        color_4 = color_3;
    }
    return float4(color_4 * _S114, _S114);
}

float4 imageGain_0(float4 texel_3, float4 gain_0, float row_3)
{
    float _S115 = texel_3.w;
    if(_S115 <= 0.0f)
    {
        return texel_3;
    }
    float3 light_1 = srgbLight_0(texel_3.xyz / _S115);
    float3 light_2 = float3(dot(tableTexel_0(3.0f, row_3).xyz, light_1), dot(tableTexel_0(4.0f, row_3).xyz, light_1), dot(tableTexel_0(5.0f, row_3).xyz, light_1));
    float4 low_1 = tableTexel_0(6.0f, row_3);
    float4 high_1 = tableTexel_0(7.0f, row_3);
    float4 curve_0 = tableTexel_0(8.0f, row_3);
    float3 _S116;
    if((curve_0.w) > 0.5f)
    {
        _S116 = gain_0.www;
    }
    else
    {
        _S116 = gain_0.xyz;
    }
    float3 g_5 = saturate(_S116);
    float3 light_3 = (light_2 + tableTexel_0(9.0f, row_3).xyz) * exp2(lerp(low_1.xyz, high_1.xyz, g_5 <= 0.0f ? float3(0.0f, 0.0f, 0.0f) : pow(max(g_5, (float3)9.99999997475242708e-07f), curve_0.xyz)) * high_1.w) - tableTexel_0(10.0f, row_3).xyz;
    return float4(srgbCurve_0(min(float3(dot(tableTexel_0(0.0f, row_3).xyz, light_3), dot(tableTexel_0(1.0f, row_3).xyz, light_3), dot(tableTexel_0(2.0f, row_3).xyz, light_3)), (float3)low_1.w)) * _S115, _S115);
}

float pathCoverage_0(float sum_2, bool evenOdd_0)
{
    float _S117 = abs(sum_2);
    if(!evenOdd_0)
    {
        return min(_S117, 1.0f);
    }
    float m_0 = _S117 - 2.0f * floor(_S117 / 2.0f);
    float _S118;
    if(m_0 <= 1.0f)
    {
        _S118 = m_0;
    }
    else
    {
        _S118 = 2.0f - m_0;
    }
    return _S118;
}

float roundRectDistance_0(float2 p_5, float4 rect_2, float4 radii_3)
{
    float2 _S119 = rect_2.xy;
    float2 _S120 = rect_2.zw;
    float2 halfSize_3 = (_S120 - _S119) * 0.5f;
    float2 q_3 = p_5 - (_S119 + _S120) * 0.5f;
    float r_3;
    if((q_3.x) < 0.0f)
    {
        if((q_3.y) < 0.0f)
        {
            r_3 = radii_3.x;
        }
        else
        {
            r_3 = radii_3.w;
        }
    }
    else
    {
        if((q_3.y) < 0.0f)
        {
            r_3 = radii_3.y;
        }
        else
        {
            r_3 = radii_3.z;
        }
    }
    float2 d_4 = abs(q_3) - halfSize_3 + r_3;
    return min(max(d_4.x, d_4.y), 0.0f) + length(max(d_4, float2((int2)int(0)))) - r_3;
}

float2 maskTexcoord_0(float2 texel_4)
{
    return (floor(texel_4) + 0.5f) * uniforms_0.texels_0.xy;
}

float clipCoverage_0(float2 pixel_1, int count_0, float row_4)
{
    int i_6 = int(0);
    float inside_1 = 1.0f;
    for(;;)
    {
        if(i_6 < count_0)
        {
        }
        else
        {
            break;
        }
        float x_4 = float(i_6) * 6.0f;
        float4 head_0 = tableTexel_0(x_4, row_4);
        float4 a_4 = tableTexel_0(x_4 + 1.0f, row_4);
        float4 b_2 = tableTexel_0(x_4 + 2.0f, row_4);
        float c_8;
        if((head_0.x) > 0.5f)
        {
            bool within_0;
            if(all(pixel_1 >= (b_2.xy)))
            {
                within_0 = all(pixel_1 < (b_2.zw));
            }
            else
            {
                within_0 = false;
            }
            float sum_3 = texture4_texture_0.SampleLevel(texture4_sampler_0, maskTexcoord_0(pixel_1 - a_4.xy), 0.0f).x;
            if(within_0)
            {
                c_8 = pathCoverage_0(sum_3, (head_0.z) > 0.5f);
            }
            else
            {
                c_8 = 0.0f;
            }
        }
        else
        {
            float3 r0_1 = tableTexel_0(x_4 + 3.0f, row_4).xyz;
            float3 r1_1 = tableTexel_0(x_4 + 4.0f, row_4).xyz;
            float3 r2_1 = tableTexel_0(x_4 + 5.0f, row_4).xyz;
            float3 h_1 = float3(pixel_1, 1.0f);
            float _S121 = dot(r2_1, h_1);
            float2 p_6 = float2(dot(r0_1, h_1), dot(r1_1, h_1)) / _S121;
            float _S122 = r2_1.x;
            float _S123 = p_6.x;
            float _S124 = p_6.y;
            float2 dx_3 = float2(r0_1.x - _S122 * _S123, r1_1.x - _S122 * _S124) / _S121;
            float _S125 = r2_1.y;
            float2 dy_3 = float2(r0_1.y - _S125 * _S123, r1_1.y - _S125 * _S124) / _S121;
            if(_S121 > 0.0f)
            {
                c_8 = roundRectCoverage_0(p_6, a_4, b_2, dx_3, dy_3);
            }
            else
            {
                c_8 = 0.0f;
            }
        }
        float _S126;
        if((head_0.y) > 0.5f)
        {
            _S126 = 1.0f - c_8;
        }
        else
        {
            _S126 = c_8;
        }
        float inside_2 = inside_1 * _S126;
        i_6 = i_6 + int(1);
        inside_1 = inside_2;
    }
    return inside_1;
}

float4 applyFilters_0(float4 color_5, float4 filter_1)
{
    int count_1 = int(filter_1.x + 0.5f);
    float _S127 = color_5.w;
    float4 c_9;
    if(_S127 > 0.0f)
    {
        c_9 = float4(color_5.xyz / _S127, _S127);
    }
    else
    {
        c_9 = float4(0.0f, 0.0f, 0.0f, 0.0f);
    }
    int i_7 = int(0);
    for(;;)
    {
        if(i_7 < count_1)
        {
        }
        else
        {
            break;
        }
        float x_5 = float(i_7) * 6.0f;
        float _S128 = filter_1.y;
        float4 head_1 = tableTexel_0(x_5, _S128);
        int kind_2 = int(head_1.x + 0.5f);
        float4 a_5 = tableTexel_0(x_5 + 1.0f, _S128);
        float4 b_3 = tableTexel_0(x_5 + 2.0f, _S128);
        if(kind_2 == int(1))
        {
            c_9 = saturate(float4(dot(a_5, c_9), dot(b_3, c_9), dot(tableTexel_0(x_5 + 3.0f, _S128), c_9), dot(tableTexel_0(x_5 + 4.0f, _S128), c_9)) + tableTexel_0(x_5 + 5.0f, _S128));
        }
        else
        {
            float4 c_10;
            if(kind_2 == int(2))
            {
                c_10 = float4(saturate(c_9.xyz * a_5.xyz + b_3.xyz), c_9.w);
            }
            else
            {
                float _S129 = a_5.w;
                float _S130 = c_9.w;
                float4 tinted_0 = blendColors_0(float4(a_5.xyz * _S129, _S129), float4(c_9.xyz * _S130, _S130), int(head_1.y + 0.5f));
                float _S131 = tinted_0.w;
                if(_S131 > 0.0f)
                {
                    c_10 = float4(saturate(tinted_0.xyz / _S131), min(_S131, 1.0f));
                }
                else
                {
                    c_10 = float4(0.0f, 0.0f, 0.0f, 0.0f);
                }
            }
            c_9 = c_10;
        }
        i_7 = i_7 + int(1);
    }
    if(count_1 > int(0))
    {
        float _S132 = c_9.w;
        c_9 = float4(c_9.xyz * _S132, _S132);
    }
    else
    {
        c_9 = color_5;
    }
    return c_9;
}

float4 shade_0(Varyings_0 v_4, float2 dx_4, float2 dy_4, float2 tx_2, float2 ty_2)
{
    float2 _S133 = tx_2;
    float2 _S134 = ty_2;
    int kind_3 = int(v_4.kindFlags_0.x + 0.5f);
    int flags_0 = int(v_4.kindFlags_0.y + 0.5f) & (KOMPOZ_CONSTANT_5);
    float2 _S135;
    float2 _S136;
    if(((KOMPOZ_CONSTANT_5) & int(32)) == int(0))
    {
        float2 _S137 = v_4.steps_0.zw;
        _S135 = v_4.steps_0.xy;
        _S136 = _S137;
    }
    else
    {
        _S135 = dx_4;
        _S136 = dy_4;
    }
    bool _S138 = kind_3 == int(10);
    float2 painted_0;
    if(_S138)
    {
        painted_0 = v_4.texcoord_0;
    }
    else
    {
        painted_0 = v_4.local_0;
    }
    float2 gx_4;
    if(_S138)
    {
        gx_4 = _S133;
    }
    else
    {
        gx_4 = _S135;
    }
    float2 gy_4;
    if(_S138)
    {
        gy_4 = _S134;
    }
    else
    {
        gy_4 = _S136;
    }
    if((flags_0 & int(4)) != int(0))
    {
        float3 h_2 = float3(v_4.local_0, 1.0f);
        float _S139 = dot(v_4.shape_0.xyz, h_2);
        float2 painted_1 = float2(dot(v_4.radii_2.xyz, h_2), dot(v_4.uv_0.xyz, h_2)) / _S139;
        float2 _S140 = v_4.shape_0.xy;
        float2 jx_1 = (v_4.radii_2.xy - painted_1.x * _S140) / _S139;
        float2 jy_1 = (v_4.uv_0.xy - painted_1.y * _S140) / _S139;
        float2 gx_5 = float2(dot(jx_1, gx_4), dot(jy_1, gx_4));
        float2 gy_5 = float2(dot(jx_1, gy_4), dot(jy_1, gy_4));
        painted_0 = painted_1;
        gx_4 = gx_5;
        gy_4 = gy_5;
    }
    bool aliased_0 = (flags_0 & int(16)) != int(0);
    if(aliased_0)
    {
        float2 _S141 = _S136 * 9.9999997473787516e-05f;
        _S135 = _S135 * 9.9999997473787516e-05f;
        _S136 = _S141;
    }
    float4 paint_4 = paintAt_0(painted_0, gx_4, gy_4, v_4.color_2, v_4.paint_3, v_4.gradient_0);
    bool edged_0 = (flags_0 & int(2)) != int(0);
    bool inTexels_0 = (flags_0 & int(64)) != int(0);
    float2 halfTexel_0;
    if(inTexels_0)
    {
        halfTexel_0 = float2(0.5f, 0.5f);
    }
    else
    {
        halfTexel_0 = v_4.params_0.zw;
    }
    float2 _S142 = v_4.uv_0.xy;
    float2 _S143 = v_4.uv_0.zw;
    float2 lowUv_0 = min(_S142, _S143) + halfTexel_0;
    float2 highUv_0 = max(_S142, _S143) - halfTexel_0;
    float2 texcoord_1;
    if(edged_0)
    {
        texcoord_1 = clamp(v_4.texcoord_0, lowUv_0, highUv_0);
    }
    else
    {
        texcoord_1 = v_4.texcoord_0;
    }
    float edge_0;
    if(edged_0)
    {
        edge_0 = roundRectCoverage_0(v_4.local_0, v_4.shape_0, float4(0.0f, 0.0f, 0.0f, 0.0f), _S135, _S136);
    }
    else
    {
        edge_0 = 1.0f;
    }
    bool _S144;
    if(drawn_0(int(0)))
    {
        _S144 = kind_3 == int(0);
    }
    else
    {
        _S144 = false;
    }
    float cover_1;
    float4 src_1;
    if(_S144)
    {
        float _S145 = roundRectCoverage_0(v_4.local_0, v_4.shape_0, v_4.radii_2, _S135, _S136);
        src_1 = paint_4;
        cover_1 = _S145;
    }
    else
    {
        if(drawn_0(int(1)))
        {
            _S144 = kind_3 == int(1);
        }
        else
        {
            _S144 = false;
        }
        if(_S144)
        {
            float w_1 = v_4.params_0.x;
            float _S146 = saturate(roundRectCoverage_0(v_4.local_0, v_4.shape_0, v_4.radii_2, _S135, _S136) - roundRectCoverage_0(v_4.local_0, float4(v_4.shape_0.xy + w_1, v_4.shape_0.zw - w_1), max(v_4.radii_2 - w_1, float4((int4)int(0))), _S135, _S136));
            src_1 = paint_4;
            cover_1 = _S146;
        }
        else
        {
            if(drawn_0(int(2)))
            {
                _S144 = kind_3 == int(2);
            }
            else
            {
                _S144 = false;
            }
            if(_S144)
            {
                float2 a_6 = v_4.shape_0.xy;
                float2 _S147 = v_4.shape_0.zw - a_6;
                float len_1 = length(_S147);
                float2 dir_0;
                if(len_1 > 0.0f)
                {
                    dir_0 = _S147 / len_1;
                }
                else
                {
                    dir_0 = float2(1.0f, 0.0f);
                }
                float2 side_0 = float2(- dir_0.y, dir_0.x);
                float2 d_5 = v_4.local_0 - a_6;
                float _S148 = len_1 * 0.5f;
                float along_1 = dot(d_5, dir_0) - _S148;
                float across_3 = dot(d_5, side_0);
                float h_3 = v_4.params_0.x;
                float reach_0 = _S148 + h_3;
                float2 gSide_0 = pixelSteps_0(side_0, _S135, _S136);
                float2 gDir_0 = pixelSteps_0(dir_0, _S135, _S136);
                float _S149 = saturate(edgeCoverage_0(across_3 - h_3, gSide_0) + edgeCoverage_0(- across_3 - h_3, - gSide_0) - 1.0f) * saturate(edgeCoverage_0(along_1 - reach_0, gDir_0) + edgeCoverage_0(- along_1 - reach_0, - gDir_0) - 1.0f);
                src_1 = paint_4;
                cover_1 = _S149;
            }
            else
            {
                if(drawn_0(int(3)))
                {
                    _S144 = kind_3 == int(3);
                }
                else
                {
                    _S144 = false;
                }
                if(_S144)
                {
                    float2 q_4 = v_4.local_0 - v_4.shape_0.xy;
                    float len_2 = length(q_4);
                    float radius_1 = v_4.shape_0.z;
                    float h_4 = v_4.params_0.x;
                    if(len_2 > 0.0f)
                    {
                        painted_0 = q_4 / len_2;
                    }
                    else
                    {
                        painted_0 = float2(1.0f, 0.0f);
                    }
                    float2 g_6 = pixelSteps_0(painted_0, _S135, _S136);
                    float ring_0 = saturate(edgeCoverage_0(len_2 - radius_1 - h_4, g_6) + edgeCoverage_0(radius_1 - h_4 - len_2, - g_6) - 1.0f);
                    float4 cap_0 = arcCap_0(q_4, radius_1, h_4, v_4.params_0.y, v_4.params_0.z, (v_4.params_0.w) > 0.5f);
                    if((cap_0.w) > 0.5f)
                    {
                        edge_0 = edgeCoverage_0(cap_0.x, pixelSteps_0(cap_0.yz, _S135, _S136));
                    }
                    else
                    {
                        edge_0 = ring_0;
                    }
                    src_1 = paint_4;
                    cover_1 = edge_0;
                }
                else
                {
                    if(drawn_0(int(4)))
                    {
                        _S144 = kind_3 == int(4);
                    }
                    else
                    {
                        _S144 = false;
                    }
                    if(_S144)
                    {
                        float sigma_2 = v_4.params_0.x;
                        if(sigma_2 > 0.0099999997764825821f)
                        {
                            cover_1 = blurredRoundRect_0(v_4.local_0, v_4.shape_0, v_4.radii_2, sigma_2);
                        }
                        else
                        {
                            cover_1 = roundRectCoverage_0(v_4.local_0, v_4.shape_0, v_4.radii_2, _S135, _S136);
                        }
                        if((v_4.params_0.y) > 0.5f)
                        {
                            edge_0 = (1.0f - cover_1) * roundRectCoverage_0(v_4.local_0, v_4.gradient_0, v_4.uv_0, _S135, _S136);
                        }
                        else
                        {
                            edge_0 = cover_1;
                        }
                        src_1 = paint_4;
                        cover_1 = edge_0;
                    }
                    else
                    {
                        if(drawn_0(int(5)))
                        {
                            _S144 = kind_3 == int(5);
                        }
                        else
                        {
                            _S144 = false;
                        }
                        if(_S144)
                        {
                            if(inTexels_0)
                            {
                                src_1 = texelsInSource_0(texcoord_1, v_4, _S135, _S136);
                            }
                            else
                            {
                                if((v_4.params_0.y) > 0.5f)
                                {
                                    src_1 = cubicSample_0(texcoord_1, 0.5f / v_4.params_0.zw);
                                }
                                else
                                {
                                    src_1 = sampleAt_0(texcoord_1, v_4, _S133, _S134);
                                }
                            }
                            bool colored_0 = (v_4.params_0.x) > 0.5f;
                            float4 _S150;
                            if(colored_0)
                            {
                                float _S151 = src_1.w;
                                _S150 = float4(src_1.xyz * _S151, _S151) * v_4.color_2.w;
                            }
                            else
                            {
                                _S150 = paint_4;
                            }
                            if(colored_0)
                            {
                                cover_1 = 1.0f;
                            }
                            else
                            {
                                cover_1 = src_1.w;
                            }
                            float _S152 = cover_1 * edge_0;
                            src_1 = _S150;
                            cover_1 = _S152;
                        }
                        else
                        {
                            if(drawn_0(int(6)))
                            {
                                _S144 = kind_3 == int(6);
                            }
                            else
                            {
                                _S144 = false;
                            }
                            if(_S144)
                            {
                                if(inTexels_0)
                                {
                                    src_1 = texelsInSource_0(texcoord_1, v_4, _S135, _S136);
                                }
                                else
                                {
                                    if((v_4.params_0.y) > 0.5f)
                                    {
                                        src_1 = cubicSample_0(texcoord_1, 0.5f / v_4.params_0.zw);
                                    }
                                    else
                                    {
                                        src_1 = sampleAt_0(texcoord_1, v_4, _S133, _S134);
                                    }
                                }
                                if((flags_0 & int(128)) != int(0))
                                {
                                    src_1 = imageColors_0(src_1, v_4.color_2.x);
                                }
                                if((flags_0 & int(256)) != int(0))
                                {
                                    uvSteps_0(v_4, _S133, _S134);
                                    float2 to_0 = v_4.gradient_0.xy;
                                    src_1 = imageGain_0(src_1, texture1_texture_0.SampleGrad(texture1_sampler_0, texcoord_1 * to_0 + v_4.gradient_0.zw, _S133 * to_0, _S134 * to_0), v_4.color_2.x);
                                }
                                src_1 = src_1 * v_4.params_0.x;
                                cover_1 = edge_0;
                            }
                            else
                            {
                                if(drawn_0(int(7)))
                                {
                                    _S144 = kind_3 == int(7);
                                }
                                else
                                {
                                    _S144 = false;
                                }
                                if(_S144)
                                {
                                    float2 _S153 = v_4.params_0.xy;
                                    bool mixed_0 = (flags_0 & int(8)) != int(0);
                                    float4 _S154 = texture0_texture_0.SampleLevel(texture0_sampler_0, (clamp(v_4.local_0, _S153 + 0.5f, v_4.params_0.zw - 0.5f) - _S153) * _S143, 0.0f);
                                    if(mixed_0)
                                    {
                                        edge_0 = 1.0f;
                                    }
                                    else
                                    {
                                        edge_0 = v_4.color_2.w;
                                    }
                                    float4 _S155 = _S154 * edge_0;
                                    if((flags_0 & int(1)) != int(0))
                                    {
                                        cover_1 = pathCoverage_0(texture1_texture_0.SampleLevel(texture1_sampler_0, (v_4.local_0 - v_4.radii_2.xy) * uniforms_0.texels_0.xy, 0.0f).x, false);
                                    }
                                    else
                                    {
                                        cover_1 = roundRectCoverage_0(v_4.local_0, v_4.shape_0, v_4.radii_2, _S135, _S136);
                                    }
                                    if(mixed_0)
                                    {
                                        cover_1 = cover_1 * v_4.color_2.w;
                                    }
                                    src_1 = _S155;
                                }
                                else
                                {
                                    if(drawn_0(int(9)))
                                    {
                                        _S144 = kind_3 == int(9);
                                    }
                                    else
                                    {
                                        _S144 = false;
                                    }
                                    if(_S144)
                                    {
                                        float d_6 = - roundRectDistance_0(v_4.local_0, v_4.shape_0, v_4.radii_2);
                                        float t_5 = saturate(d_6 / v_4.params_0.x);
                                        if(d_6 > 0.0f)
                                        {
                                            float _S156 = v_4.params_0.y;
                                            if(_S156 <= 0.0f)
                                            {
                                                _S144 = true;
                                            }
                                            else
                                            {
                                                _S144 = d_6 < (_S156 - 0.0009765625f);
                                            }
                                        }
                                        else
                                        {
                                            _S144 = false;
                                        }
                                        if(_S144)
                                        {
                                            float _S157 = 1.0f - t_5;
                                            edge_0 = max(exp(-4.0f * _S157 * _S157) - 0.017999999225139618f, 0.0f);
                                        }
                                        else
                                        {
                                            edge_0 = 0.0f;
                                        }
                                        src_1 = paint_4;
                                        cover_1 = edge_0;
                                    }
                                    else
                                    {
                                        if(drawn_0(int(8)))
                                        {
                                            _S144 = kind_3 == int(8);
                                        }
                                        else
                                        {
                                            _S144 = false;
                                        }
                                        if(_S144)
                                        {
                                            float _S158 = pathCoverage_0(tableLoad_0(texture0_texture_0, texture0_sampler_0, int2(floor(v_4.local_0 - v_4.params_0.xy))).x, (v_4.params_0.z) > 0.5f);
                                            src_1 = paint_4;
                                            cover_1 = _S158;
                                        }
                                        else
                                        {
                                            if(drawn_0(int(10)))
                                            {
                                                _S144 = _S138;
                                            }
                                            else
                                            {
                                                _S144 = false;
                                            }
                                            if(_S144)
                                            {
                                                if((v_4.params_0.z) > 0.5f)
                                                {
                                                    src_1 = blendColors_0(paint_4, v_4.vertexColor_0, int(v_4.params_0.x + 0.5f));
                                                }
                                                else
                                                {
                                                    src_1 = paint_4;
                                                }
                                                src_1 = src_1 * v_4.params_0.y;
                                                cover_1 = 1.0f;
                                            }
                                            else
                                            {
                                                src_1 = paint_4;
                                                cover_1 = 0.0f;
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
    if(aliased_0)
    {
        int _S159;
        if(cover_1 > 0.5f)
        {
            _S159 = int(1);
        }
        else
        {
            _S159 = int(0);
        }
        cover_1 = float(_S159);
    }
    if((KOMPOZ_CONSTANT_2) != int(0))
    {
        cover_1 = cover_1 * clipCoverage_0(v_4.position_0.xy + uniforms_0.origin_0.xy, int(v_4.filter_0.z + 0.5f), v_4.filter_0.w);
    }
    if((KOMPOZ_CONSTANT_3) != int(0))
    {
        src_1 = applyFilters_0(src_1, v_4.filter_0);
    }
    return finish_0(src_1, cover_1, v_4.position_0.xy);
}

float4 fs(Varyings_0 v_5) : SV_TARGET
{
    Varyings_0 _S160 = v_5;
    float2 _S161 = float2((int2)int(0));
    int instanceKind_0 = int(_S160.kindFlags_0.x + 0.5f);
    bool exact_0;
    if((uniforms_0.origin_0.z) > 0.5f)
    {
        exact_0 = instanceKind_0 != int(10);
    }
    else
    {
        exact_0 = false;
    }
    if(exact_0)
    {
        exact_0 = any((_S160.steps_0) != 0.0f);
    }
    else
    {
        exact_0 = false;
    }
    if(exact_0)
    {
        float2 q_5 = _S160.position_0.xy + uniforms_0.origin_0.xy - _S160.move_0;
        float _S162 = q_5.x;
        float _S163 = q_5.y;
        _S160.local_0 = float2(_S160.steps_0.x * _S162 + _S160.steps_0.z * _S163, _S160.steps_0.y * _S162 + _S160.steps_0.w * _S163);
        if(instanceKind_0 == int(5))
        {
            exact_0 = true;
        }
        else
        {
            exact_0 = instanceKind_0 == int(6);
        }
        if(exact_0)
        {
            _S160.texcoord_0 = lerp(_S160.uv_0.xy, _S160.uv_0.zw, (_S160.local_0 - _S160.shape_0.xy) / (_S160.shape_0.zw - _S160.shape_0.xy));
        }
    }
    float2 dx_5;
    float2 dy_5;
    float2 tx_3;
    float2 ty_3;
    if(((KOMPOZ_CONSTANT_5) & int(32)) != int(0))
    {
        float q_6 = 1.0f / _S160.w_0;
        float2 lq_0 = _S160.local_0 * q_6;
        float2 dy_6 = (ddy(lq_0) - _S160.local_0 * ddy(q_6)) / q_6;
        float2 tx_4 = ddx(_S160.texcoord_0);
        float2 ty_4 = ddy(_S160.texcoord_0);
        dx_5 = (ddx(lq_0) - _S160.local_0 * ddx(q_6)) / q_6;
        dy_5 = dy_6;
        tx_3 = tx_4;
        ty_3 = ty_4;
    }
    else
    {
        dx_5 = _S161;
        dy_5 = _S161;
        tx_3 = _S161;
        ty_3 = _S161;
    }
    bool _S164 = drawn_0(int(0));
    if(_S164)
    {
        exact_0 = true;
    }
    else
    {
        exact_0 = drawn_0(int(7));
    }
    if(exact_0)
    {
        exact_0 = (uniforms_0.origin_0.z) <= 0.5f;
    }
    else
    {
        exact_0 = false;
    }
    bool quick_0;
    if(exact_0)
    {
        float4 a_7 = abs(_S160.inside_0);
        if((a_7.x) <= 1.0f)
        {
            exact_0 = (a_7.y) <= 1.0f;
        }
        else
        {
            exact_0 = false;
        }
        if(exact_0)
        {
            exact_0 = true;
        }
        else
        {
            if((a_7.z) <= 1.0f)
            {
                exact_0 = (a_7.w) <= 1.0f;
            }
            else
            {
                exact_0 = false;
            }
        }
        quick_0 = exact_0;
    }
    else
    {
        quick_0 = false;
    }
    float4 result_0;
    if(quick_0)
    {
        bool layer_0;
        if(drawn_0(int(7)))
        {
            if(!_S164)
            {
                exact_0 = true;
            }
            else
            {
                exact_0 = int(_S160.kindFlags_0.x + 0.5f) == int(7);
            }
            layer_0 = exact_0;
        }
        else
        {
            layer_0 = false;
        }
        if(layer_0)
        {
            result_0 = texture0_texture_0.SampleLevel(texture0_sampler_0, _S160.texcoord_0, 0.0f) * _S160.color_2.w;
        }
        else
        {
            result_0 = _S160.color_2;
        }
        result_0 = finish_0(result_0, 1.0f, _S160.position_0.xy);
    }
    else
    {
        result_0 = shade_0(_S160, dx_5, dy_5, tx_3, ty_3);
    }
    return result_0;
}

