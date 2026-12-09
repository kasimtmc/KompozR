#include <metal_stdlib>
#include <metal_math>
#include <metal_texture>
using namespace metal;
constant int fc_FILTERED_0 [[function_constant(3)]];
constant int FILTERED_0 = is_function_constant_defined(fc_FILTERED_0) ? fc_FILTERED_0 : int(1);
constant int fc_CLIPPED_0 [[function_constant(2)]];
constant int CLIPPED_0 = is_function_constant_defined(fc_CLIPPED_0) ? fc_CLIPPED_0 : int(1);
constant int fc_PAINTS_0 [[function_constant(1)]];
constant int PAINTS_0 = is_function_constant_defined(fc_PAINTS_0) ? fc_PAINTS_0 : int(63);
constant int fc_FLAGS_0 [[function_constant(5)]];
constant int FLAGS_0 = is_function_constant_defined(fc_FLAGS_0) ? fc_FLAGS_0 : int(511);
constant int fc_HOW_0 [[function_constant(4)]];
constant int HOW_0 = is_function_constant_defined(fc_HOW_0) ? fc_HOW_0 : int(-1);
constant int fc_KINDS_0 [[function_constant(0)]];
constant int KINDS_0 = is_function_constant_defined(fc_KINDS_0) ? fc_KINDS_0 : int(2047);
bool drawn_0(int kind_0)
{
    return (KINDS_0 & (int(1) << uint(kind_0))) != int(0);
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
        _S9 = (c_1 - float3(_S7) ) * float3(s_0)  / float3((_S8 - _S7)) ;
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
        float3 _S16 = float3(l_0) ;
        out_0 = _S16 + (c_3 - _S16) * _S16 / float3((l_0 - _S13)) ;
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
        float3 _S17 = float3(l_0) ;
        out_0 = _S17 + (out_0 - _S17) * float3((1.0f - l_0))  / float3((_S14 - l_0)) ;
    }
    return out_0;
}

float3 setLum_0(float3 c_4, float l_1)
{
    return clipColor_0(c_4 + float3((l_1 - lum_0(c_4))) );
}

float hardLight_0(float s_1, float b_0)
{
    float _S18;
    if(s_1 <= 0.5f)
    {
        _S18 = b_0 * 2.0f * s_1;
    }
    else
    {
        float _S19 = 2.0f * s_1 - 1.0f;
        _S18 = b_0 + _S19 - b_0 * _S19;
    }
    return _S18;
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
        cs_1 = s_2.xyz / float3(sa_0) ;
    }
    else
    {
        cs_1 = float3(0.0f, 0.0f, 0.0f);
    }
    float3 cb_1;
    if(da_0 > 0.0f)
    {
        cb_1 = d_0.xyz / float3(da_0) ;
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
                    float _S20 = 1.0f - sa_0;
                    fs_0 = 1.0f;
                    fd_0 = _S20;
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
                                        float _S21 = 1.0f - sa_0;
                                        fs_0 = 0.0f;
                                        fd_0 = _S21;
                                    }
                                    else
                                    {
                                        if(mode_1 == int(3))
                                        {
                                            float _S22 = 1.0f - sa_0;
                                            fs_0 = da_0;
                                            fd_0 = _S22;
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
                                                    float _S23 = 1.0f - sa_0;
                                                    fs_0 = 1.0f - da_0;
                                                    fd_0 = _S23;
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
        out_1 = s_2 * float4(fs_0)  + d_0 * float4(fd_0) ;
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
                float _S24 = sa_0 * da_0;
                out_1 = float4(s_2.xyz * float3((1.0f - da_0))  + d_0.xyz * float3((1.0f - sa_0))  + float3(_S24)  * b_1, sa_0 + da_0 - _S24);
            }
        }
    }
    return out_1;
}

struct Uniforms_0
{
    float4 toClip_0;
    float4 texels_0;
    float4 blend_0;
    float4 origin_0;
};

struct KernelContext_0
{
    Uniforms_0 constant* uniforms_0;
    texture2d<float, access::sample> texture0_texture_0;
    sampler texture0_sampler_0;
    texture2d<float, access::sample> texture3_texture_0;
    sampler texture3_sampler_0;
    texture2d<float, access::sample> texture2_texture_0;
    sampler texture2_sampler_0;
    texture2d<float, access::sample> texture5_texture_0;
    sampler texture5_sampler_0;
    texture2d<float, access::sample> texture1_texture_0;
    sampler texture1_sampler_0;
    texture2d<float, access::sample> texture4_texture_0;
    sampler texture4_sampler_0;
};

float4 finish_0(float4 src_0, float cover_0, float2 pixel_0, KernelContext_0 thread* kernelContext_0)
{
    int how_0;
    if(HOW_0 >= int(0))
    {
        how_0 = HOW_0;
    }
    else
    {
        how_0 = int(kernelContext_0->uniforms_0->blend_0.y + 0.5f);
    }
    float4 _S25 = float4(cover_0) ;
    float4 _S26 = src_0 * _S25;
    float4 out_2;
    if(how_0 == int(1))
    {
        out_2 = mix(float4(1.0f, 1.0f, 1.0f, 1.0f), src_0, _S25);
    }
    else
    {
        if(how_0 == int(2))
        {
            out_2 = float4(0.0f, 0.0f, 0.0f, mix(1.0f, src_0.w, cover_0));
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
                    float4 _S27 = ((kernelContext_0->texture3_texture_0).sample((kernelContext_0->texture3_sampler_0), (pixel_0 * kernelContext_0->uniforms_0->blend_0.zw), level((0.0f))));
                    out_2 = mix(_S27, blendColors_0(src_0, _S27, int(kernelContext_0->uniforms_0->blend_0.x + 0.5f)), _S25);
                }
                else
                {
                    out_2 = _S26;
                }
            }
        }
    }
    return out_2;
}

bool paints_0(int paint_0)
{
    return (PAINTS_0 & (int(1) << uint(paint_0))) != int(0);
}

float tableWidth_0(KernelContext_0 thread* kernelContext_1)
{
    return round(1.0f / kernelContext_1->uniforms_0->texels_0.z);
}

float4 tableTexel_0(float x_0, float row_0, KernelContext_0 thread* kernelContext_2)
{
    float4 _S28 = ((kernelContext_2->texture2_texture_0).read(uint2((int2(int(x_0 + 0.5f), int(row_0 + 0.5f))))));
    return _S28;
}

float4 tableTexel_1(float x_1, float row_1, KernelContext_0 thread* kernelContext_3)
{
    float4 _S29 = ((kernelContext_3->texture2_texture_0).read(uint2((int2(int(x_1 + 0.5f), int(row_1 + 0.5f))))));
    return _S29;
}

float4 paintOne_0(float2 p_0, float2 gx_0, float2 gy_0, float4 color_0, float4 paint_1, float4 g_0, bool second_0, KernelContext_0 thread* kernelContext_4)
{
    int kind_1 = int(paint_1.x + 0.5f);
    bool found_0;
    if(kind_1 == int(0))
    {
        found_0 = true;
    }
    else
    {
        found_0 = (PAINTS_0 & int(-2)) == int(0);
    }
    if(found_0)
    {
        return color_0;
    }
    int bits_0 = int(paint_1.y + 0.5f);
    float row_2 = paint_1.w;
    float2 _S30;
    float2 _S31;
    float2 _S32;
    if((bits_0 & int(8)) != int(0))
    {
        float3 h_0 = float3(p_0, 1.0f);
        float _S33 = tableWidth_0(kernelContext_4);
        float last_0 = _S33 - 1.0f;
        float4 _S34 = tableTexel_0(last_0 - 2.0f, row_2, kernelContext_4);
        float3 r0_0 = _S34.xyz;
        float4 _S35 = tableTexel_0(last_0 - 1.0f, row_2, kernelContext_4);
        float3 r1_0 = _S35.xyz;
        float4 _S36 = tableTexel_0(last_0, row_2, kernelContext_4);
        float3 r2_0 = _S36.xyz;
        float2 _S37 = float2(dot(r2_0, h_0)) ;
        float2 _S38 = float2(dot(r0_0, h_0), dot(r1_0, h_0)) / _S37;
        float2 _S39 = r2_0.xy;
        float2 jx_0 = (r0_0.xy - float2(_S38.x)  * _S39) / _S37;
        float2 jy_0 = (r1_0.xy - float2(_S38.y)  * _S39) / _S37;
        float2 _S40 = float2(dot(jx_0, gx_0), dot(jy_0, gx_0));
        float2 _S41 = float2(dot(jx_0, gy_0), dot(jy_0, gy_0));
        _S30 = _S38;
        _S31 = _S40;
        _S32 = _S41;
    }
    else
    {
        _S30 = p_0;
        _S31 = gx_0;
        _S32 = gy_0;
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
            texel_0 = ((kernelContext_4->texture5_texture_0).sample((kernelContext_4->texture5_sampler_0), (_S30), gradient2d((_S31), (_S32))));
        }
        else
        {
            texel_0 = ((kernelContext_4->texture1_texture_0).sample((kernelContext_4->texture1_sampler_0), (_S30), gradient2d((_S31), (_S32))));
        }
        if((bits_0 & int(48)) != int(0))
        {
            thread float2 size_0;
            if(second_0)
            {
                thread float _S42 = size_0.x;
                thread float _S43 = size_0.y;
                texture2d<float, access::sample> _S44 = kernelContext_4->texture5_texture_0;
                (*((&_S42)) = (_S44).get_width(0)),(*((&_S43)) = (_S44).get_height(0));
                size_0.y = _S43;
                size_0.x = _S42;
            }
            else
            {
                thread float _S45 = size_0.x;
                thread float _S46 = size_0.y;
                texture2d<float, access::sample> _S47 = kernelContext_4->texture1_texture_0;
                (*((&_S45)) = (_S47).get_width(0)),(*((&_S46)) = (_S47).get_height(0));
                size_0.y = _S46;
                size_0.x = _S45;
            }
            float2 at_0 = _S30 * size_0;
            float2 fade_0 = saturate(float2(1.0f)  - abs(at_0 - clamp(at_0, float2(0.5f) , size_0 - float2(0.5f) )));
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
            texel_0 = texel_0 * float4((t_0 * before_0)) ;
        }
        return texel_0 * float4(color_0.w) ;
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
        float2 _S48 = g_0.xy;
        float2 d_1 = g_0.zw - _S48;
        float len2_0 = dot(d_1, d_1);
        if(len2_0 > 0.0f)
        {
            t_0 = dot(_S30 - _S48, d_1) / len2_0;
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
            float _S49 = g_0.z;
            if(_S49 > 0.0f)
            {
                t_0 = length(_S30 - g_0.xy) / _S49;
            }
            else
            {
                t_0 = 0.0f;
            }
        }
        else
        {
            float a_0 = atan2(_S30.y - g_0.y, _S30.x - g_0.x);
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
    bool _S50 = tile_0 == int(3);
    if(_S50)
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
        found_0 = _S50;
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
            float _S51 = abs(t_0);
            float t_1 = _S51 - 2.0f * floor(_S51 / 2.0f);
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
    int _S52 = int(paint_1.z + 0.5f);
    float4 _S53 = tableTexel_0(0.0f, row_2, kernelContext_4);
    float4 _S54 = tableTexel_0(1.0f, row_2, kernelContext_4);
    float before_1 = _S54.x;
    found_0 = t_0 <= before_1;
    before_0 = before_1;
    texel_0 = _S53;
    float4 straight_0 = _S53;
    i_0 = int(1);
    for(;;)
    {
        if(i_0 < _S52)
        {
        }
        else
        {
            break;
        }
        float _S55 = float(i_0) * 2.0f;
        float4 _S56 = tableTexel_0(_S55, row_2, kernelContext_4);
        float4 _S57 = tableTexel_0(_S55 + 1.0f, row_2, kernelContext_4);
        float offset_0 = _S57.x;
        bool _S58;
        if(!found_0)
        {
            _S58 = t_0 <= offset_0;
        }
        else
        {
            _S58 = false;
        }
        if(_S58)
        {
            float span_0 = offset_0 - before_0;
            float _S59;
            if(span_0 > 0.0f)
            {
                _S59 = (t_0 - before_0) / span_0;
            }
            else
            {
                _S59 = 1.0f;
            }
            float4 _S60 = mix(texel_0, _S56, float4(_S59) );
            found_0 = true;
            straight_0 = _S60;
        }
        int i_1 = i_0 + int(1);
        before_0 = offset_0;
        texel_0 = _S56;
        i_0 = i_1;
    }
    if(found_0)
    {
    }
    else
    {
        straight_0 = texel_0;
    }
    float _S61 = straight_0.w;
    return float4(straight_0.xyz * float3(_S61) , _S61) * float4(color_0.w)  * float4(shown_0) ;
}

float4 paintAt_0(float2 p_1, float2 gx_1, float2 gy_1, float4 color_1, float4 paint_2, float4 g_1, KernelContext_0 thread* kernelContext_5)
{
    bool _S62;
    if(!paints_0(int(5)))
    {
        _S62 = true;
    }
    else
    {
        _S62 = int(paint_2.x + 0.5f) != int(5);
    }
    if(_S62)
    {
        float4 _S63 = paintOne_0(p_1, gx_1, gy_1, color_1, paint_2, g_1, false, kernelContext_5);
        return _S63;
    }
    thread array<float4, int(5)> texel_1;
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
        float4 _S64 = tableTexel_0(float(i_2), paint_2.w, kernelContext_5);
        texel_1[i_2] = _S64;
        i_2 = i_2 + int(1);
    }
    float4 one_0 = float4(1.0f, 1.0f, 1.0f, 1.0f);
    float4 _S65 = paintOne_0(p_1, gx_1, gy_1, one_0, texel_1[int(0)], texel_1[int(1)], false, kernelContext_5);
    float4 _S66 = paintOne_0(p_1, gx_1, gy_1, one_0, texel_1[int(2)], texel_1[int(3)], true, kernelContext_5);
    return blendColors_0(_S66, _S65, int(texel_1[int(4)].x + 0.5f)) * float4(color_1.w) ;
}

float edgeCoverage_0(float d_2, float2 g_2)
{
    float _S67 = max(length(g_2), 9.99999997475242708e-07f);
    float2 n_0 = abs(g_2) / float2(_S67) ;
    float _S68 = n_0.x;
    float _S69 = n_0.y;
    float _S70 = max(_S68, _S69);
    float _S71 = min(_S68, _S69);
    float _S72 = _S70 + _S71;
    float u_0 = clamp(0.5f * _S72 - d_2 / _S67, 0.0f, _S72);
    float _S73 = max(2.0f * _S70 * _S71, 9.999999960041972e-13f);
    float _S74;
    if(u_0 <= _S71)
    {
        _S74 = u_0 * u_0 / _S73;
    }
    else
    {
        if(u_0 <= _S70)
        {
            _S74 = (u_0 - 0.5f * _S71) / _S70;
        }
        else
        {
            float _S75 = _S72 - u_0;
            _S74 = 1.0f - _S75 * _S75 / _S73;
        }
    }
    return _S74;
}

float2 pixelSteps_0(float2 n_1, float2 dx_0, float2 dy_0)
{
    return float2(dot(dx_0, n_1), dot(dy_0, n_1));
}

float roundRectCoverage_0(float2 p_2, float4 rect_0, float4 radii_0, float2 dx_1, float2 dy_1)
{
    float _S76 = dx_1.x;
    float _S77 = dy_1.x;
    float _S78 = dx_1.y;
    float _S79 = dy_1.y;
    float2 _S80 = float2(0.5f) ;
    float2 _S81 = rect_0.xy;
    float2 _S82 = rect_0.zw;
    float2 _S83 = min(p_2 - _S81, _S82 - p_2);
    float _S84 = radii_0.x;
    float _S85 = radii_0.y;
    float _S86 = radii_0.z;
    float _S87 = radii_0.w;
    float _S88 = max(max(_S84, _S85), max(_S86, _S87));
    bool _S89;
    if(all(_S83 >= (_S80 * float2(abs(_S76) + abs(_S77), abs(_S78) + abs(_S79)))))
    {
        if((_S83.x) >= _S88)
        {
            _S89 = true;
        }
        else
        {
            _S89 = (_S83.y) >= _S88;
        }
    }
    else
    {
        _S89 = false;
    }
    if(_S89)
    {
        return 1.0f;
    }
    float2 gx_2 = float2(_S76, _S77);
    float2 gy_2 = float2(_S78, _S79);
    float _S90 = p_2.x;
    float _S91 = p_2.y;
    float straight_1 = saturate(edgeCoverage_0(rect_0.x - _S90, - gx_2) + edgeCoverage_0(_S90 - rect_0.z, gx_2) - 1.0f) * saturate(edgeCoverage_0(rect_0.y - _S91, - gy_2) + edgeCoverage_0(_S91 - rect_0.w, gy_2) - 1.0f);
    float2 halfSize_0 = (_S82 - _S81) * _S80;
    float2 q_0 = p_2 - (_S81 + _S82) * _S80;
    bool _S92 = (q_0.x) < 0.0f;
    float r_1;
    if(_S92)
    {
        if((q_0.y) < 0.0f)
        {
            r_1 = _S84;
        }
        else
        {
            r_1 = _S87;
        }
    }
    else
    {
        if((q_0.y) < 0.0f)
        {
            r_1 = _S85;
        }
        else
        {
            r_1 = _S86;
        }
    }
    float2 corner_0 = abs(q_0) - halfSize_0 + float2(r_1) ;
    float len_0 = length(corner_0);
    float2 _S93;
    if(len_0 > 0.0f)
    {
        _S93 = corner_0 / float2(len_0) ;
    }
    else
    {
        _S93 = float2(0.70709997415542603f, 0.70709997415542603f);
    }
    int _S94;
    if(_S92)
    {
        _S94 = int(-1);
    }
    else
    {
        _S94 = int(1);
    }
    float _S95 = float(_S94);
    if((q_0.y) < 0.0f)
    {
        _S94 = int(-1);
    }
    else
    {
        _S94 = int(1);
    }
    float curved_0 = edgeCoverage_0(len_0 - r_1, pixelSteps_0(_S93 * float2(_S95, float(_S94)), dx_1, dy_1));
    if(r_1 > 0.0f)
    {
        _S89 = (corner_0.x) > 0.0f;
    }
    else
    {
        _S89 = false;
    }
    if(_S89)
    {
        _S89 = (corner_0.y) > 0.0f;
    }
    else
    {
        _S89 = false;
    }
    if(_S89)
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
    float4 _S96 = float4(0.0f, 1.0f, 0.0f, 0.0f);
    float _S97 = - (start_0 + sweep_0 * 0.5f);
    float c_5 = cos(_S97);
    float s_3 = sin(_S97);
    float _S98 = q_1.x;
    float _S99 = q_1.y;
    float _S100 = s_3 * _S98 + c_5 * _S99;
    thread float2 p_3 = float2(c_5 * _S98 - s_3 * _S99, _S100);
    int _S101;
    if(_S100 < 0.0f)
    {
        _S101 = int(-1);
    }
    else
    {
        _S101 = int(1);
    }
    float mirror_0 = float(_S101);
    p_3.y = abs(p_3.y);
    float _S102 = cos(aperture_0);
    float _S103 = sin(aperture_0);
    float2 end_0 = float2(_S102, _S103);
    bool _S104;
    if(aperture_0 < 3.1415901184082031f)
    {
        _S104 = (atan2(p_3.y, p_3.x)) > aperture_0;
    }
    else
    {
        _S104 = false;
    }
    float4 field_0;
    if(_S104)
    {
        float2 v_0 = p_3 - end_0 * float2(radius_0) ;
        float2 outward_0 = float2(- _S103, _S102);
        thread float2 n_2 = outward_0;
        float d_3;
        float2 _S105;
        if(roundCaps_0)
        {
            float l_2 = length(v_0);
            float _S106 = l_2 - halfSize_1;
            if(l_2 > 0.0f)
            {
                _S105 = v_0 / float2(l_2) ;
            }
            else
            {
                _S105 = outward_0;
            }
            n_2 = _S105;
            d_3 = _S106;
        }
        else
        {
            float along_0 = dot(v_0, outward_0);
            float toward_0 = dot(v_0, end_0);
            float across_0 = abs(toward_0) - halfSize_1;
            float _S107 = max(along_0, 0.0f);
            float _S108 = max(across_0, 0.0f);
            float l_3 = length(float2(_S107, _S108));
            bool _S109 = across_0 <= 0.0f;
            if(_S109)
            {
                d_3 = along_0;
            }
            else
            {
                d_3 = l_3;
            }
            if(_S109)
            {
                _S104 = true;
            }
            else
            {
                _S104 = l_3 <= 0.0f;
            }
            if(_S104)
            {
                _S105 = outward_0;
            }
            else
            {
                float2 _S110 = outward_0 * float2(_S107) ;
                if(toward_0 < 0.0f)
                {
                    _S101 = int(-1);
                }
                else
                {
                    _S101 = int(1);
                }
                _S105 = (_S110 + end_0 * float2(float(_S101))  * float2(_S108) ) / float2(l_3) ;
            }
            n_2 = _S105;
        }
        n_2.y = n_2.y * mirror_0;
        field_0 = float4(d_3, c_5 * n_2.x + s_3 * n_2.y, - s_3 * n_2.x + c_5 * n_2.y, 1.0f);
    }
    else
    {
        field_0 = _S96;
    }
    return field_0;
}

float2 erf2_0(float2 x_2)
{
    float2 _S111 = float2((vec<int,2>(sign((x_2)))));
    float2 a_1 = abs(x_2);
    float2 _S112 = float2(1.0f)  + (float2(0.27839300036430359f)  + (float2(0.23038899898529053f)  + float2(0.07810799777507782f)  * (a_1 * a_1)) * a_1) * a_1;
    float2 _S113 = _S112 * _S112;
    return _S111 - _S111 / (_S113 * _S113);
}

float gaussian_0(float x_3, float sigma_0)
{
    return exp(- (x_3 * x_3) / (2.0f * sigma_0 * sigma_0)) / (sqrt(6.2831854820251465f) * sigma_0);
}

float blurredRoundRect_0(float2 p_4, float4 rect_1, float4 radii_1, float sigma_1)
{
    float2 _S114 = rect_1.xy;
    float2 _S115 = rect_1.zw;
    float2 _S116 = float2(0.5f) ;
    float2 halfSize_2 = (_S115 - _S114) * _S116;
    float2 q_2 = p_4 - (_S114 + _S115) * _S116;
    float _S117 = q_2.x;
    float _S118;
    if(_S117 < 0.0f)
    {
        if((q_2.y) < 0.0f)
        {
            _S118 = radii_1.x;
        }
        else
        {
            _S118 = radii_1.w;
        }
    }
    else
    {
        if((q_2.y) < 0.0f)
        {
            _S118 = radii_1.y;
        }
        else
        {
            _S118 = radii_1.z;
        }
    }
    float _S119 = q_2.y;
    float _S120 = halfSize_2.y;
    float low_0 = _S119 - _S120;
    float high_0 = _S119 + _S120;
    float start_1 = clamp(-3.0f * sigma_1, low_0, high_0);
    float step_0 = (clamp(3.0f * sigma_1, low_0, high_0) - start_1) / 4.0f;
    float _S121 = start_1 + step_0 * 0.5f;
    int i_3 = int(0);
    float y_0 = _S121;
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
        float _S122 = min(_S120 - _S118 - abs(_S119 - y_0), 0.0f);
        float curved_1 = halfSize_2.x - _S118 + sqrt(max(0.0f, _S118 * _S118 - _S122 * _S122));
        float2 integral_0 = _S116 + _S116 * erf2_0((float2(_S117)  + float2(- curved_1, curved_1)) * float2((sqrt(0.5f) / sigma_1)) );
        float value_1 = value_0 + (integral_0.y - integral_0.x) * gaussian_0(y_0, sigma_1) * step_0;
        float y_1 = y_0 + step_0;
        i_3 = i_3 + int(1);
        y_0 = y_1;
        value_0 = value_1;
    }
    return value_0;
}

float4 texelOf_0(int2 at_1, int level_0, int2 size_1, KernelContext_0 thread* kernelContext_6)
{
    float4 _S123 = ((kernelContext_6->texture0_texture_0).read(uint2((clamp(at_1, int2(int(0), int(0)), size_1 - int2(int(1)) ))), uint((level_0))));
    return _S123;
}

float mitchell_0(float x_4)
{
    float _S124 = abs(x_4);
    float _S125;
    if(_S124 < 1.0f)
    {
        _S125 = (7.0f * _S124 * _S124 * _S124 - 12.0f * _S124 * _S124 + 5.3333334922790527f) / 6.0f;
    }
    else
    {
        if(_S124 < 2.0f)
        {
            _S125 = (-2.3333332538604736f * _S124 * _S124 * _S124 + 12.0f * _S124 * _S124 - 20.0f * _S124 + 10.666666984558105f) / 6.0f;
        }
        else
        {
            _S125 = 0.0f;
        }
    }
    return _S125;
}

float4 texelsAt_0(float2 g_3, float2 offset_1, int quality_0, float2 gx_3, float2 gy_3, KernelContext_0 thread* kernelContext_7)
{
    texture2d<float, access::sample> _S126 = kernelContext_7->texture0_texture_0;
    sampler _S127 = kernelContext_7->texture0_sampler_0;
    thread uint w0_0;
    thread uint h0_0;
    thread uint levels_0;
    (*((&w0_0)) = (_S126).get_width((0U))),(*((&h0_0)) = (_S126).get_height((0U))),(*((&levels_0)) = (_S126).get_num_mip_levels());
    if(quality_0 == int(2))
    {
        float4 _S128 = texelOf_0(int2(floor(g_3) - offset_1), int(0), int2(int(w0_0), int(h0_0)), kernelContext_7);
        return _S128;
    }
    int j_0;
    if(quality_0 == int(1))
    {
        float2 t_2 = g_3 - float2(0.5f) ;
        float2 base_0 = floor(t_2);
        float2 _S129 = t_2 - base_0;
        thread float4 sum_0 = float4(int4(int(0)) );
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
            float _S130 = float(j_0);
            float _S131 = mitchell_0(_S130 - _S129.y);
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
                float _S132 = float(i_4);
                float4 _S133 = texelOf_0(int2(base_0 + float2(_S132, _S130) - offset_1), int(0), int2(int(w0_0), int(h0_0)), kernelContext_7);
                sum_0 = sum_0 + _S133 * float4((mitchell_0(_S132 - _S129.x) * _S131)) ;
                i_4 = i_4 + int(1);
            }
            j_0 = j_0 + int(1);
        }
        sum_0.w = saturate(sum_0.w);
        return float4(clamp(sum_0.xyz, float3(int3(int(0)) ), float3(sum_0.w) ), sum_0.w);
    }
    if(quality_0 == int(3))
    {
        j_0 = clamp(int(floor(log2(max(max(length(gx_3), length(gy_3)), 9.99999993922529029e-09f)) + 0.5f)), int(0), min(int(4), int(levels_0) - int(1)));
    }
    else
    {
        j_0 = int(0);
    }
    int2 _S134 = int2(int(1), int(1));
    int2 _S135 = max(int2(int(w0_0 >> uint(j_0)), int(h0_0 >> uint(j_0))), _S134);
    float2 _S136 = float2((1.0f / float(int(1) << uint(j_0)))) ;
    float2 t_3 = g_3 * _S136 - float2(0.5f) ;
    float2 base_1 = floor(t_3);
    float2 f_0 = t_3 - base_1;
    int2 _S137 = int2(base_1 - offset_1 * _S136);
    float4 _S138 = texelOf_0(_S137, j_0, _S135, kernelContext_7);
    float4 _S139 = texelOf_0(_S137 + int2(int(1), int(0)), j_0, _S135, kernelContext_7);
    float4 _S140 = texelOf_0(_S137 + int2(int(0), int(1)), j_0, _S135, kernelContext_7);
    float4 _S141 = texelOf_0(_S137 + _S134, j_0, _S135, kernelContext_7);
    float4 _S142 = float4(f_0.x) ;
    return mix(mix(_S138, _S139, _S142), mix(_S140, _S141, _S142), float4(f_0.y) );
}

struct Varyings_0
{
    float4 position_0;
    float2 local_0;
    float w_0;
    float2 texcoord_0;
    float4 vertexColor_0;
    [[flat]] float4 shape_0;
    [[flat]] float4 radii_2;
    [[flat]] float4 color_2;
    [[flat]] float4 params_0;
    [[flat]] float4 uv_0;
    [[flat]] float2 kindFlags_0;
    [[flat]] float4 paint_3;
    [[flat]] float4 gradient_0;
    [[flat]] float4 filter_0;
    [[flat]] float4 steps_0;
    [[flat]] float2 move_0;
    float4 inside_0;
};

float4 texelsInSource_0(float2 g_4, const Varyings_0 thread* v_1, float2 dx_2, float2 dy_2, KernelContext_0 thread* kernelContext_8)
{
    float2 across_1 = (v_1->uv_0.zw - v_1->uv_0.xy) / (v_1->shape_0.zw - v_1->shape_0.xy);
    float4 _S143 = texelsAt_0(g_4, v_1->params_0.zw, int(v_1->params_0.y + 0.5f), across_1 * dx_2, across_1 * dy_2, kernelContext_8);
    return _S143;
}

float4 cubicSample_0(float2 uv_1, float2 size_2, KernelContext_0 thread* kernelContext_9)
{
    float2 _S144 = float2(0.5f) ;
    float2 t_4 = uv_1 * size_2 - _S144;
    float2 base_2 = floor(t_4);
    float2 _S145 = t_4 - base_2;
    thread float4 sum_1 = float4(int4(int(0)) );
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
        float _S146 = float(j_1);
        float _S147 = mitchell_0(_S146 - _S145.y);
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
            float _S148 = float(i_5);
            sum_1 = sum_1 + ((kernelContext_9->texture0_texture_0).sample((kernelContext_9->texture0_sampler_0), ((base_2 + float2(_S148, _S146) + _S144) / size_2), level((0.0f)))) * float4((mitchell_0(_S148 - _S145.x) * _S147)) ;
            i_5 = i_5 + int(1);
        }
        j_1 = j_1 + int(1);
    }
    sum_1.w = saturate(sum_1.w);
    return float4(clamp(sum_1.xyz, float3(int3(int(0)) ), float3(sum_1.w) ), sum_1.w);
}

void uvSteps_0(const Varyings_0 thread* v_2, float2 thread* tx_0, float2 thread* ty_0)
{
    if((FLAGS_0 & int(32)) == int(0))
    {
        float2 across_2 = (v_2->uv_0.zw - v_2->uv_0.xy) / (v_2->shape_0.zw - v_2->shape_0.xy);
        float4 _S149 = v_2->steps_0;
        *tx_0 = across_2 * v_2->steps_0.xy;
        *ty_0 = across_2 * _S149.zw;
    }
    return;
}

float4 sampleAt_0(float2 uv_2, const Varyings_0 thread* v_3, float2 tx_1, float2 ty_1, KernelContext_0 thread* kernelContext_10)
{
    thread float2 _S150 = tx_1;
    thread float2 _S151 = ty_1;
    uvSteps_0(v_3, &_S150, &_S151);
    return ((kernelContext_10->texture0_texture_0).sample((kernelContext_10->texture0_sampler_0), (uv_2), gradient2d((_S150), (_S151))));
}

float3 srgbLight_0(float3 c_6)
{
    float3 a_2 = abs(c_6);
    return float3((vec<int,3>(sign((c_6))))) * select(pow((max(a_2, float3(0.040449999272823334f) ) + float3(0.054999999701976776f) ) / float3(1.0549999475479126f) , float3(2.4000000953674316f) ), a_2 / float3(12.920000076293945f) , a_2 <= (float3(0.040449999272823334f) ));
}

float3 srgbCurve_0(float3 c_7)
{
    float3 a_3 = abs(c_7);
    return float3((vec<int,3>(sign((c_7))))) * select(float3(1.0549999475479126f)  * pow(max(a_3, float3(0.0031308000907301903f) ), float3(0.4166666567325592f) ) - float3(0.054999999701976776f) , a_3 * float3(12.920000076293945f) , a_3 <= (float3(0.0031308000907301903f) ));
}

float4 imageColors_0(float4 texel_2, float row_3, KernelContext_0 thread* kernelContext_11)
{
    float _S152 = texel_2.w;
    if(_S152 <= 0.0f)
    {
        return texel_2;
    }
    float3 _S153 = float3(_S152) ;
    float3 light_0 = srgbLight_0(texel_2.xyz / _S153);
    float4 _S154 = tableTexel_1(0.0f, row_3, kernelContext_11);
    float4 _S155 = tableTexel_1(1.0f, row_3, kernelContext_11);
    float4 _S156 = tableTexel_1(2.0f, row_3, kernelContext_11);
    float3 color_3 = srgbCurve_0(float3(dot(_S154.xyz, light_0), dot(_S155.xyz, light_0), dot(_S156.xyz, light_0)));
    float3 color_4;
    if((_S154.w) < 0.5f)
    {
        color_4 = saturate(color_3);
    }
    else
    {
        color_4 = color_3;
    }
    return float4(color_4 * _S153, _S152);
}

float4 imageGain_0(float4 texel_3, float4 gain_0, float row_4, KernelContext_0 thread* kernelContext_12)
{
    float _S157 = texel_3.w;
    if(_S157 <= 0.0f)
    {
        return texel_3;
    }
    float3 _S158 = float3(_S157) ;
    float3 light_1 = srgbLight_0(texel_3.xyz / _S158);
    float4 _S159 = tableTexel_1(3.0f, row_4, kernelContext_12);
    float _S160 = dot(_S159.xyz, light_1);
    float4 _S161 = tableTexel_1(4.0f, row_4, kernelContext_12);
    float _S162 = dot(_S161.xyz, light_1);
    float4 _S163 = tableTexel_1(5.0f, row_4, kernelContext_12);
    float3 light_2 = float3(_S160, _S162, dot(_S163.xyz, light_1));
    float4 _S164 = tableTexel_1(6.0f, row_4, kernelContext_12);
    float4 _S165 = tableTexel_1(7.0f, row_4, kernelContext_12);
    float4 _S166 = tableTexel_1(8.0f, row_4, kernelContext_12);
    float3 _S167;
    if((_S166.w) > 0.5f)
    {
        _S167 = gain_0.www;
    }
    else
    {
        _S167 = gain_0.xyz;
    }
    float3 g_5 = saturate(_S167);
    float3 g_6 = select(pow(max(g_5, float3(9.99999997475242708e-07f) ), _S166.xyz), float3(0.0f, 0.0f, 0.0f), g_5 <= (float3(0.0f) ));
    float4 _S168 = tableTexel_1(9.0f, row_4, kernelContext_12);
    float3 _S169 = (light_2 + _S168.xyz) * exp2(mix(_S164.xyz, _S165.xyz, g_6) * float3(_S165.w) );
    float4 _S170 = tableTexel_1(10.0f, row_4, kernelContext_12);
    float3 light_3 = _S169 - _S170.xyz;
    float4 _S171 = tableTexel_1(0.0f, row_4, kernelContext_12);
    float _S172 = dot(_S171.xyz, light_3);
    float4 _S173 = tableTexel_1(1.0f, row_4, kernelContext_12);
    float _S174 = dot(_S173.xyz, light_3);
    float4 _S175 = tableTexel_1(2.0f, row_4, kernelContext_12);
    return float4(srgbCurve_0(min(float3(_S172, _S174, dot(_S175.xyz, light_3)), float3(_S164.w) )) * _S158, _S157);
}

float pathCoverage_0(float sum_2, bool evenOdd_0)
{
    float _S176 = abs(sum_2);
    if(!evenOdd_0)
    {
        return min(_S176, 1.0f);
    }
    float m_0 = _S176 - 2.0f * floor(_S176 / 2.0f);
    float _S177;
    if(m_0 <= 1.0f)
    {
        _S177 = m_0;
    }
    else
    {
        _S177 = 2.0f - m_0;
    }
    return _S177;
}

float roundRectDistance_0(float2 p_5, float4 rect_2, float4 radii_3)
{
    float2 _S178 = rect_2.xy;
    float2 _S179 = rect_2.zw;
    float2 _S180 = float2(0.5f) ;
    float2 halfSize_3 = (_S179 - _S178) * _S180;
    float2 q_3 = p_5 - (_S178 + _S179) * _S180;
    float r_2;
    if((q_3.x) < 0.0f)
    {
        if((q_3.y) < 0.0f)
        {
            r_2 = radii_3.x;
        }
        else
        {
            r_2 = radii_3.w;
        }
    }
    else
    {
        if((q_3.y) < 0.0f)
        {
            r_2 = radii_3.y;
        }
        else
        {
            r_2 = radii_3.z;
        }
    }
    float2 d_4 = abs(q_3) - halfSize_3 + float2(r_2) ;
    return min(max(d_4.x, d_4.y), 0.0f) + length(max(d_4, float2(int2(int(0)) ))) - r_2;
}

float2 maskTexcoord_0(float2 texel_4, KernelContext_0 thread* kernelContext_13)
{
    return (floor(texel_4) + float2(0.5f) ) * kernelContext_13->uniforms_0->texels_0.xy;
}

float clipCoverage_0(float2 pixel_1, int count_0, float row_5, KernelContext_0 thread* kernelContext_14)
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
        float x_5 = float(i_6) * 6.0f;
        float4 _S181 = tableTexel_0(x_5, row_5, kernelContext_14);
        float4 _S182 = tableTexel_0(x_5 + 1.0f, row_5, kernelContext_14);
        float4 _S183 = tableTexel_0(x_5 + 2.0f, row_5, kernelContext_14);
        float c_8;
        if((_S181.x) > 0.5f)
        {
            bool within_0;
            if(all(pixel_1 >= (_S183.xy)))
            {
                within_0 = all(pixel_1 < (_S183.zw));
            }
            else
            {
                within_0 = false;
            }
            float2 _S184 = maskTexcoord_0(pixel_1 - _S182.xy, kernelContext_14);
            float sum_3 = ((kernelContext_14->texture4_texture_0).sample((kernelContext_14->texture4_sampler_0), (_S184), level((0.0f)))).x;
            if(within_0)
            {
                c_8 = pathCoverage_0(sum_3, (_S181.z) > 0.5f);
            }
            else
            {
                c_8 = 0.0f;
            }
        }
        else
        {
            float4 _S185 = tableTexel_0(x_5 + 3.0f, row_5, kernelContext_14);
            float3 r0_1 = _S185.xyz;
            float4 _S186 = tableTexel_0(x_5 + 4.0f, row_5, kernelContext_14);
            float3 r1_1 = _S186.xyz;
            float4 _S187 = tableTexel_0(x_5 + 5.0f, row_5, kernelContext_14);
            float3 r2_1 = _S187.xyz;
            float3 h_1 = float3(pixel_1, 1.0f);
            float _S188 = dot(r2_1, h_1);
            float2 _S189 = float2(_S188) ;
            float2 p_6 = float2(dot(r0_1, h_1), dot(r1_1, h_1)) / _S189;
            float _S190 = r2_1.x;
            float _S191 = p_6.x;
            float _S192 = p_6.y;
            float2 dx_3 = float2(r0_1.x - _S190 * _S191, r1_1.x - _S190 * _S192) / _S189;
            float _S193 = r2_1.y;
            float2 dy_3 = float2(r0_1.y - _S193 * _S191, r1_1.y - _S193 * _S192) / _S189;
            if(_S188 > 0.0f)
            {
                c_8 = roundRectCoverage_0(p_6, _S182, _S183, dx_3, dy_3);
            }
            else
            {
                c_8 = 0.0f;
            }
        }
        float _S194;
        if((_S181.y) > 0.5f)
        {
            _S194 = 1.0f - c_8;
        }
        else
        {
            _S194 = c_8;
        }
        float inside_2 = inside_1 * _S194;
        i_6 = i_6 + int(1);
        inside_1 = inside_2;
    }
    return inside_1;
}

float4 applyFilters_0(float4 color_5, float4 filter_1, KernelContext_0 thread* kernelContext_15)
{
    int count_1 = int(filter_1.x + 0.5f);
    float _S195 = color_5.w;
    float4 c_9;
    if(_S195 > 0.0f)
    {
        c_9 = float4(color_5.xyz / float3(_S195) , _S195);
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
        float x_6 = float(i_7) * 6.0f;
        float _S196 = filter_1.y;
        float4 _S197 = tableTexel_1(x_6, _S196, kernelContext_15);
        int kind_2 = int(_S197.x + 0.5f);
        float4 _S198 = tableTexel_1(x_6 + 1.0f, _S196, kernelContext_15);
        float4 _S199 = tableTexel_1(x_6 + 2.0f, _S196, kernelContext_15);
        if(kind_2 == int(1))
        {
            float4 _S200 = tableTexel_1(x_6 + 3.0f, _S196, kernelContext_15);
            float4 _S201 = tableTexel_1(x_6 + 4.0f, _S196, kernelContext_15);
            float4 _S202 = tableTexel_1(x_6 + 5.0f, _S196, kernelContext_15);
            c_9 = saturate(float4(dot(_S198, c_9), dot(_S199, c_9), dot(_S200, c_9), dot(_S201, c_9)) + _S202);
        }
        else
        {
            float4 c_10;
            if(kind_2 == int(2))
            {
                c_10 = float4(saturate(c_9.xyz * _S198.xyz + _S199.xyz), c_9.w);
            }
            else
            {
                float _S203 = _S198.w;
                float _S204 = c_9.w;
                float4 tinted_0 = blendColors_0(float4(_S198.xyz * float3(_S203) , _S203), float4(c_9.xyz * float3(_S204) , _S204), int(_S197.y + 0.5f));
                float _S205 = tinted_0.w;
                if(_S205 > 0.0f)
                {
                    c_10 = float4(saturate(tinted_0.xyz / float3(_S205) ), min(_S205, 1.0f));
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
        float _S206 = c_9.w;
        c_9 = float4(c_9.xyz * float3(_S206) , _S206);
    }
    else
    {
        c_9 = color_5;
    }
    return c_9;
}

float4 shade_0(const Varyings_0 thread* v_4, float2 dx_4, float2 dy_4, float2 tx_2, float2 ty_2, KernelContext_0 thread* kernelContext_16)
{
    thread float2 _S207 = tx_2;
    thread float2 _S208 = ty_2;
    int kind_3 = int(v_4->kindFlags_0.x + 0.5f);
    int flags_0 = int(v_4->kindFlags_0.y + 0.5f) & FLAGS_0;
    float2 _S209;
    float2 _S210;
    if((FLAGS_0 & int(32)) == int(0))
    {
        float2 _S211 = v_4->steps_0.zw;
        _S209 = v_4->steps_0.xy;
        _S210 = _S211;
    }
    else
    {
        _S209 = dx_4;
        _S210 = dy_4;
    }
    bool _S212 = kind_3 == int(10);
    float2 painted_0;
    if(_S212)
    {
        painted_0 = v_4->texcoord_0;
    }
    else
    {
        painted_0 = v_4->local_0;
    }
    float2 gx_4;
    if(_S212)
    {
        gx_4 = _S207;
    }
    else
    {
        gx_4 = _S209;
    }
    float2 gy_4;
    if(_S212)
    {
        gy_4 = _S208;
    }
    else
    {
        gy_4 = _S210;
    }
    if((flags_0 & int(4)) != int(0))
    {
        float3 h_2 = float3(v_4->local_0, 1.0f);
        float2 _S213 = float2(dot(v_4->shape_0.xyz, h_2)) ;
        float2 painted_1 = float2(dot(v_4->radii_2.xyz, h_2), dot(v_4->uv_0.xyz, h_2)) / _S213;
        float2 _S214 = v_4->shape_0.xy;
        float2 jx_1 = (v_4->radii_2.xy - float2(painted_1.x)  * _S214) / _S213;
        float2 jy_1 = (v_4->uv_0.xy - float2(painted_1.y)  * _S214) / _S213;
        float2 gx_5 = float2(dot(jx_1, gx_4), dot(jy_1, gx_4));
        float2 gy_5 = float2(dot(jx_1, gy_4), dot(jy_1, gy_4));
        painted_0 = painted_1;
        gx_4 = gx_5;
        gy_4 = gy_5;
    }
    bool aliased_0 = (flags_0 & int(16)) != int(0);
    if(aliased_0)
    {
        float2 _S215 = float2(9.9999997473787516e-05f) ;
        float2 _S216 = _S210 * _S215;
        _S209 = _S209 * _S215;
        _S210 = _S216;
    }
    float4 _S217 = v_4->color_2;
    float4 _S218 = v_4->gradient_0;
    float4 _S219 = paintAt_0(painted_0, gx_4, gy_4, v_4->color_2, v_4->paint_3, v_4->gradient_0, kernelContext_16);
    bool edged_0 = (flags_0 & int(2)) != int(0);
    bool inTexels_0 = (flags_0 & int(64)) != int(0);
    float2 halfTexel_0;
    if(inTexels_0)
    {
        halfTexel_0 = float2(0.5f, 0.5f);
    }
    else
    {
        halfTexel_0 = v_4->params_0.zw;
    }
    float4 _S220 = v_4->uv_0;
    float2 _S221 = v_4->uv_0.xy;
    float2 _S222 = v_4->uv_0.zw;
    float2 lowUv_0 = min(_S221, _S222) + halfTexel_0;
    float2 highUv_0 = max(_S221, _S222) - halfTexel_0;
    float2 texcoord_1;
    if(edged_0)
    {
        texcoord_1 = clamp(v_4->texcoord_0, lowUv_0, highUv_0);
    }
    else
    {
        texcoord_1 = v_4->texcoord_0;
    }
    float edge_0;
    if(edged_0)
    {
        edge_0 = roundRectCoverage_0(v_4->local_0, v_4->shape_0, float4(0.0f, 0.0f, 0.0f, 0.0f), _S209, _S210);
    }
    else
    {
        edge_0 = 1.0f;
    }
    bool _S223;
    if(drawn_0(int(0)))
    {
        _S223 = kind_3 == int(0);
    }
    else
    {
        _S223 = false;
    }
    float cover_1;
    float4 src_1;
    if(_S223)
    {
        float _S224 = roundRectCoverage_0(v_4->local_0, v_4->shape_0, v_4->radii_2, _S209, _S210);
        src_1 = _S219;
        cover_1 = _S224;
    }
    else
    {
        if(drawn_0(int(1)))
        {
            _S223 = kind_3 == int(1);
        }
        else
        {
            _S223 = false;
        }
        if(_S223)
        {
            float w_1 = v_4->params_0.x;
            float2 _S225 = float2(w_1) ;
            float _S226 = saturate(roundRectCoverage_0(v_4->local_0, v_4->shape_0, v_4->radii_2, _S209, _S210) - roundRectCoverage_0(v_4->local_0, float4(v_4->shape_0.xy + _S225, v_4->shape_0.zw - _S225), max(v_4->radii_2 - float4(w_1) , float4(int4(int(0)) )), _S209, _S210));
            src_1 = _S219;
            cover_1 = _S226;
        }
        else
        {
            if(drawn_0(int(2)))
            {
                _S223 = kind_3 == int(2);
            }
            else
            {
                _S223 = false;
            }
            if(_S223)
            {
                float2 a_4 = v_4->shape_0.xy;
                float2 _S227 = v_4->shape_0.zw - a_4;
                float len_1 = length(_S227);
                float2 dir_0;
                if(len_1 > 0.0f)
                {
                    dir_0 = _S227 / float2(len_1) ;
                }
                else
                {
                    dir_0 = float2(1.0f, 0.0f);
                }
                float2 side_0 = float2(- dir_0.y, dir_0.x);
                float2 d_5 = v_4->local_0 - a_4;
                float _S228 = len_1 * 0.5f;
                float along_1 = dot(d_5, dir_0) - _S228;
                float across_3 = dot(d_5, side_0);
                float h_3 = v_4->params_0.x;
                float reach_0 = _S228 + h_3;
                float2 gSide_0 = pixelSteps_0(side_0, _S209, _S210);
                float2 gDir_0 = pixelSteps_0(dir_0, _S209, _S210);
                float _S229 = saturate(edgeCoverage_0(across_3 - h_3, gSide_0) + edgeCoverage_0(- across_3 - h_3, - gSide_0) - 1.0f) * saturate(edgeCoverage_0(along_1 - reach_0, gDir_0) + edgeCoverage_0(- along_1 - reach_0, - gDir_0) - 1.0f);
                src_1 = _S219;
                cover_1 = _S229;
            }
            else
            {
                if(drawn_0(int(3)))
                {
                    _S223 = kind_3 == int(3);
                }
                else
                {
                    _S223 = false;
                }
                if(_S223)
                {
                    float2 q_4 = v_4->local_0 - v_4->shape_0.xy;
                    float len_2 = length(q_4);
                    float radius_1 = v_4->shape_0.z;
                    float4 _S230 = v_4->params_0;
                    float h_4 = v_4->params_0.x;
                    if(len_2 > 0.0f)
                    {
                        painted_0 = q_4 / float2(len_2) ;
                    }
                    else
                    {
                        painted_0 = float2(1.0f, 0.0f);
                    }
                    float2 g_7 = pixelSteps_0(painted_0, _S209, _S210);
                    float ring_0 = saturate(edgeCoverage_0(len_2 - radius_1 - h_4, g_7) + edgeCoverage_0(radius_1 - h_4 - len_2, - g_7) - 1.0f);
                    float4 cap_0 = arcCap_0(q_4, radius_1, h_4, _S230.y, _S230.z, (_S230.w) > 0.5f);
                    if((cap_0.w) > 0.5f)
                    {
                        edge_0 = edgeCoverage_0(cap_0.x, pixelSteps_0(cap_0.yz, _S209, _S210));
                    }
                    else
                    {
                        edge_0 = ring_0;
                    }
                    src_1 = _S219;
                    cover_1 = edge_0;
                }
                else
                {
                    if(drawn_0(int(4)))
                    {
                        _S223 = kind_3 == int(4);
                    }
                    else
                    {
                        _S223 = false;
                    }
                    if(_S223)
                    {
                        float4 _S231 = v_4->params_0;
                        float sigma_2 = v_4->params_0.x;
                        if(sigma_2 > 0.0099999997764825821f)
                        {
                            cover_1 = blurredRoundRect_0(v_4->local_0, v_4->shape_0, v_4->radii_2, sigma_2);
                        }
                        else
                        {
                            cover_1 = roundRectCoverage_0(v_4->local_0, v_4->shape_0, v_4->radii_2, _S209, _S210);
                        }
                        if((_S231.y) > 0.5f)
                        {
                            edge_0 = (1.0f - cover_1) * roundRectCoverage_0(v_4->local_0, _S218, _S220, _S209, _S210);
                        }
                        else
                        {
                            edge_0 = cover_1;
                        }
                        src_1 = _S219;
                        cover_1 = edge_0;
                    }
                    else
                    {
                        if(drawn_0(int(5)))
                        {
                            _S223 = kind_3 == int(5);
                        }
                        else
                        {
                            _S223 = false;
                        }
                        if(_S223)
                        {
                            if(inTexels_0)
                            {
                                float4 _S232 = texelsInSource_0(texcoord_1, v_4, _S209, _S210, kernelContext_16);
                                src_1 = _S232;
                            }
                            else
                            {
                                float4 _S233 = v_4->params_0;
                                if((v_4->params_0.y) > 0.5f)
                                {
                                    float4 _S234 = cubicSample_0(texcoord_1, float2(0.5f)  / _S233.zw, kernelContext_16);
                                    src_1 = _S234;
                                }
                                else
                                {
                                    float4 _S235 = sampleAt_0(texcoord_1, v_4, _S207, _S208, kernelContext_16);
                                    src_1 = _S235;
                                }
                            }
                            bool colored_0 = (v_4->params_0.x) > 0.5f;
                            float4 _S236;
                            if(colored_0)
                            {
                                float _S237 = src_1.w;
                                _S236 = float4(src_1.xyz * float3(_S237) , _S237) * float4(_S217.w) ;
                            }
                            else
                            {
                                _S236 = _S219;
                            }
                            if(colored_0)
                            {
                                cover_1 = 1.0f;
                            }
                            else
                            {
                                cover_1 = src_1.w;
                            }
                            float _S238 = cover_1 * edge_0;
                            src_1 = _S236;
                            cover_1 = _S238;
                        }
                        else
                        {
                            if(drawn_0(int(6)))
                            {
                                _S223 = kind_3 == int(6);
                            }
                            else
                            {
                                _S223 = false;
                            }
                            if(_S223)
                            {
                                if(inTexels_0)
                                {
                                    float4 _S239 = texelsInSource_0(texcoord_1, v_4, _S209, _S210, kernelContext_16);
                                    src_1 = _S239;
                                }
                                else
                                {
                                    float4 _S240 = v_4->params_0;
                                    if((v_4->params_0.y) > 0.5f)
                                    {
                                        float4 _S241 = cubicSample_0(texcoord_1, float2(0.5f)  / _S240.zw, kernelContext_16);
                                        src_1 = _S241;
                                    }
                                    else
                                    {
                                        float4 _S242 = sampleAt_0(texcoord_1, v_4, _S207, _S208, kernelContext_16);
                                        src_1 = _S242;
                                    }
                                }
                                if((flags_0 & int(128)) != int(0))
                                {
                                    float4 _S243 = imageColors_0(src_1, _S217.x, kernelContext_16);
                                    src_1 = _S243;
                                }
                                if((flags_0 & int(256)) != int(0))
                                {
                                    uvSteps_0(v_4, &_S207, &_S208);
                                    float2 to_0 = _S218.xy;
                                    float4 _S244 = imageGain_0(src_1, ((kernelContext_16->texture1_texture_0).sample((kernelContext_16->texture1_sampler_0), (texcoord_1 * to_0 + _S218.zw), gradient2d((_S207 * to_0), (_S208 * to_0)))), _S217.x, kernelContext_16);
                                    src_1 = _S244;
                                }
                                src_1 = src_1 * float4(v_4->params_0.x) ;
                                cover_1 = edge_0;
                            }
                            else
                            {
                                if(drawn_0(int(7)))
                                {
                                    _S223 = kind_3 == int(7);
                                }
                                else
                                {
                                    _S223 = false;
                                }
                                if(_S223)
                                {
                                    float2 _S245 = v_4->local_0;
                                    float2 _S246 = v_4->params_0.xy;
                                    float2 _S247 = float2(0.5f) ;
                                    bool mixed_0 = (flags_0 & int(8)) != int(0);
                                    float4 _S248 = ((kernelContext_16->texture0_texture_0).sample((kernelContext_16->texture0_sampler_0), ((clamp(v_4->local_0, _S246 + _S247, v_4->params_0.zw - _S247) - _S246) * _S222), level((0.0f))));
                                    if(mixed_0)
                                    {
                                        edge_0 = 1.0f;
                                    }
                                    else
                                    {
                                        edge_0 = _S217.w;
                                    }
                                    float4 _S249 = _S248 * float4(edge_0) ;
                                    if((flags_0 & int(1)) != int(0))
                                    {
                                        cover_1 = pathCoverage_0(((kernelContext_16->texture1_texture_0).sample((kernelContext_16->texture1_sampler_0), ((_S245 - v_4->radii_2.xy) * kernelContext_16->uniforms_0->texels_0.xy), level((0.0f)))).x, false);
                                    }
                                    else
                                    {
                                        cover_1 = roundRectCoverage_0(_S245, v_4->shape_0, v_4->radii_2, _S209, _S210);
                                    }
                                    if(mixed_0)
                                    {
                                        cover_1 = cover_1 * _S217.w;
                                    }
                                    src_1 = _S249;
                                }
                                else
                                {
                                    if(drawn_0(int(9)))
                                    {
                                        _S223 = kind_3 == int(9);
                                    }
                                    else
                                    {
                                        _S223 = false;
                                    }
                                    if(_S223)
                                    {
                                        float d_6 = - roundRectDistance_0(v_4->local_0, v_4->shape_0, v_4->radii_2);
                                        float4 _S250 = v_4->params_0;
                                        float t_5 = saturate(d_6 / v_4->params_0.x);
                                        if(d_6 > 0.0f)
                                        {
                                            float _S251 = _S250.y;
                                            if(_S251 <= 0.0f)
                                            {
                                                _S223 = true;
                                            }
                                            else
                                            {
                                                _S223 = d_6 < (_S251 - 0.0009765625f);
                                            }
                                        }
                                        else
                                        {
                                            _S223 = false;
                                        }
                                        if(_S223)
                                        {
                                            float _S252 = 1.0f - t_5;
                                            edge_0 = max(exp(-4.0f * _S252 * _S252) - 0.017999999225139618f, 0.0f);
                                        }
                                        else
                                        {
                                            edge_0 = 0.0f;
                                        }
                                        src_1 = _S219;
                                        cover_1 = edge_0;
                                    }
                                    else
                                    {
                                        if(drawn_0(int(8)))
                                        {
                                            _S223 = kind_3 == int(8);
                                        }
                                        else
                                        {
                                            _S223 = false;
                                        }
                                        if(_S223)
                                        {
                                            float4 _S253 = ((kernelContext_16->texture0_texture_0).read(uint2((int2(floor(v_4->local_0 - v_4->params_0.xy))))));
                                            float _S254 = pathCoverage_0(_S253.x, (v_4->params_0.z) > 0.5f);
                                            src_1 = _S219;
                                            cover_1 = _S254;
                                        }
                                        else
                                        {
                                            if(drawn_0(int(10)))
                                            {
                                                _S223 = _S212;
                                            }
                                            else
                                            {
                                                _S223 = false;
                                            }
                                            if(_S223)
                                            {
                                                float4 _S255 = v_4->params_0;
                                                if((v_4->params_0.z) > 0.5f)
                                                {
                                                    src_1 = blendColors_0(_S219, v_4->vertexColor_0, int(_S255.x + 0.5f));
                                                }
                                                else
                                                {
                                                    src_1 = _S219;
                                                }
                                                src_1 = src_1 * float4(_S255.y) ;
                                                cover_1 = 1.0f;
                                            }
                                            else
                                            {
                                                src_1 = _S219;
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
        int _S256;
        if(cover_1 > 0.5f)
        {
            _S256 = int(1);
        }
        else
        {
            _S256 = int(0);
        }
        cover_1 = float(_S256);
    }
    if(CLIPPED_0 != int(0))
    {
        float _S257 = clipCoverage_0(v_4->position_0.xy + kernelContext_16->uniforms_0->origin_0.xy, int(v_4->filter_0.z + 0.5f), v_4->filter_0.w, kernelContext_16);
        cover_1 = cover_1 * _S257;
    }
    if(FILTERED_0 != int(0))
    {
        float4 _S258 = applyFilters_0(src_1, v_4->filter_0, kernelContext_16);
        src_1 = _S258;
    }
    float4 _S259 = finish_0(src_1, cover_1, v_4->position_0.xy, kernelContext_16);
    return _S259;
}

struct pixelOutput_0
{
    float4 output_0 [[color(0)]];
};

struct pixelInput_0
{
    float2 local_1 [[user(LOCAL)]];
    float w_2 [[user(DEPTH_W)]];
    float2 texcoord_2 [[user(TEXCOORD)]];
    float4 vertexColor_1 [[user(VERTEXCOLOR)]];
    [[flat]] float4 shape_1 [[user(SHAPE)]];
    [[flat]] float4 radii_4 [[user(RADII)]];
    [[flat]] float4 color_6 [[user(COLOR)]];
    [[flat]] float4 params_1 [[user(PARAMS)]];
    [[flat]] float4 uv_3 [[user(UV)]];
    [[flat]] float2 kindFlags_1 [[user(KIND)]];
    [[flat]] float4 paint_4 [[user(PAINT)]];
    [[flat]] float4 gradient_1 [[user(GRADIENT)]];
    [[flat]] float4 filter_2 [[user(FILTER)]];
    [[flat]] float4 steps_1 [[user(STEPS)]];
    [[flat]] float2 move_1 [[user(MOVE)]];
    float4 inside_3 [[user(INSIDE)]];
};

[[fragment]] pixelOutput_0 fs(pixelInput_0 _S260 [[stage_in]], float4 position_1 [[position]], Uniforms_0 constant* uniforms_1 [[buffer(0)]], texture2d<float, access::sample> texture0_texture_1 [[texture(0)]], sampler texture0_sampler_1 [[sampler(0)]], texture2d<float, access::sample> texture3_texture_1 [[texture(3)]], sampler texture3_sampler_1 [[sampler(3)]], texture2d<float, access::sample> texture2_texture_1 [[texture(2)]], sampler texture2_sampler_1 [[sampler(2)]], texture2d<float, access::sample> texture5_texture_1 [[texture(5)]], sampler texture5_sampler_1 [[sampler(5)]], texture2d<float, access::sample> texture1_texture_1 [[texture(1)]], sampler texture1_sampler_1 [[sampler(1)]], texture2d<float, access::sample> texture4_texture_1 [[texture(4)]], sampler texture4_sampler_1 [[sampler(4)]])
{
    thread KernelContext_0 kernelContext_17;
    (&kernelContext_17)->uniforms_0 = uniforms_1;
    (&kernelContext_17)->texture0_texture_0 = texture0_texture_1;
    (&kernelContext_17)->texture0_sampler_0 = texture0_sampler_1;
    (&kernelContext_17)->texture3_texture_0 = texture3_texture_1;
    (&kernelContext_17)->texture3_sampler_0 = texture3_sampler_1;
    (&kernelContext_17)->texture2_texture_0 = texture2_texture_1;
    (&kernelContext_17)->texture2_sampler_0 = texture2_sampler_1;
    (&kernelContext_17)->texture5_texture_0 = texture5_texture_1;
    (&kernelContext_17)->texture5_sampler_0 = texture5_sampler_1;
    (&kernelContext_17)->texture1_texture_0 = texture1_texture_1;
    (&kernelContext_17)->texture1_sampler_0 = texture1_sampler_1;
    (&kernelContext_17)->texture4_texture_0 = texture4_texture_1;
    (&kernelContext_17)->texture4_sampler_0 = texture4_sampler_1;
    thread Varyings_0 _S261;
    (&_S261)->position_0 = position_1;
    (&_S261)->local_0 = _S260.local_1;
    (&_S261)->w_0 = _S260.w_2;
    (&_S261)->texcoord_0 = _S260.texcoord_2;
    (&_S261)->vertexColor_0 = _S260.vertexColor_1;
    (&_S261)->shape_0 = _S260.shape_1;
    (&_S261)->radii_2 = _S260.radii_4;
    (&_S261)->color_2 = _S260.color_6;
    (&_S261)->params_0 = _S260.params_1;
    (&_S261)->uv_0 = _S260.uv_3;
    (&_S261)->kindFlags_0 = _S260.kindFlags_1;
    (&_S261)->paint_3 = _S260.paint_4;
    (&_S261)->gradient_0 = _S260.gradient_1;
    (&_S261)->filter_0 = _S260.filter_2;
    (&_S261)->steps_0 = _S260.steps_1;
    (&_S261)->move_0 = _S260.move_1;
    (&_S261)->inside_0 = _S260.inside_3;
    float2 _S262 = float2(int2(int(0)) );
    int instanceKind_0 = int((&_S261)->kindFlags_0.x + 0.5f);
    bool exact_0;
    if((uniforms_1->origin_0.z) > 0.5f)
    {
        exact_0 = instanceKind_0 != int(10);
    }
    else
    {
        exact_0 = false;
    }
    if(exact_0)
    {
        exact_0 = any(((&_S261)->steps_0) != (float4(0.0f) ));
    }
    else
    {
        exact_0 = false;
    }
    if(exact_0)
    {
        float2 q_5 = (&_S261)->position_0.xy + uniforms_1->origin_0.xy - (&_S261)->move_0;
        float _S263 = q_5.x;
        float _S264 = q_5.y;
        (&_S261)->local_0 = float2((&_S261)->steps_0.x * _S263 + (&_S261)->steps_0.z * _S264, (&_S261)->steps_0.y * _S263 + (&_S261)->steps_0.w * _S264);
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
            (&_S261)->texcoord_0 = mix((&_S261)->uv_0.xy, (&_S261)->uv_0.zw, ((&_S261)->local_0 - (&_S261)->shape_0.xy) / ((&_S261)->shape_0.zw - (&_S261)->shape_0.xy));
        }
    }
    float2 dx_5;
    float2 dy_5;
    float2 tx_3;
    float2 ty_3;
    if((FLAGS_0 & int(32)) != int(0))
    {
        float q_6 = 1.0f / (&_S261)->w_0;
        float2 _S265 = float2(q_6) ;
        float2 lq_0 = (&_S261)->local_0 * _S265;
        float2 dy_6 = (dfdy(lq_0) - (&_S261)->local_0 * float2(dfdy(q_6)) ) / _S265;
        float2 tx_4 = dfdx((&_S261)->texcoord_0);
        float2 ty_4 = dfdy((&_S261)->texcoord_0);
        dx_5 = (dfdx(lq_0) - (&_S261)->local_0 * float2(dfdx(q_6)) ) / _S265;
        dy_5 = dy_6;
        tx_3 = tx_4;
        ty_3 = ty_4;
    }
    else
    {
        dx_5 = _S262;
        dy_5 = _S262;
        tx_3 = _S262;
        ty_3 = _S262;
    }
    bool _S266 = drawn_0(int(0));
    if(_S266)
    {
        exact_0 = true;
    }
    else
    {
        exact_0 = drawn_0(int(7));
    }
    if(exact_0)
    {
        exact_0 = (uniforms_1->origin_0.z) <= 0.5f;
    }
    else
    {
        exact_0 = false;
    }
    bool quick_0;
    if(exact_0)
    {
        float4 a_5 = abs((&_S261)->inside_0);
        if((a_5.x) <= 1.0f)
        {
            exact_0 = (a_5.y) <= 1.0f;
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
            if((a_5.z) <= 1.0f)
            {
                exact_0 = (a_5.w) <= 1.0f;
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
            if(!_S266)
            {
                exact_0 = true;
            }
            else
            {
                exact_0 = int((&_S261)->kindFlags_0.x + 0.5f) == int(7);
            }
            layer_0 = exact_0;
        }
        else
        {
            layer_0 = false;
        }
        if(layer_0)
        {
            result_0 = (((&kernelContext_17)->texture0_texture_0).sample(((&kernelContext_17)->texture0_sampler_0), ((&_S261)->texcoord_0), level((0.0f)))) * float4((&_S261)->color_2.w) ;
        }
        else
        {
            result_0 = (&_S261)->color_2;
        }
        float4 _S267 = finish_0(result_0, 1.0f, (&_S261)->position_0.xy, &kernelContext_17);
        result_0 = _S267;
    }
    else
    {
        thread Varyings_0 _S268 = _S261;
        float4 _S269 = shade_0(&_S268, dx_5, dy_5, tx_3, ty_3, &kernelContext_17);
        result_0 = _S269;
    }
    pixelOutput_0 _S270 = { result_0 };
    return _S270;
}

