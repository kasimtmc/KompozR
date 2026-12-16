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
    float4 rowR_0;
    float4 rowG_0;
    float4 rowB_0;
    float4 chroma_0;
    float4 tone_0;
    float4 extra_0;
};

cbuffer uniforms_0 : register(b0)
{
    Uniforms_0 uniforms_0;
}
Texture2D<float4 > plane0_texture_0 : register(t0);

SamplerState plane0_sampler_0 : register(s0);

float2 unturn_0(float2 q_0, int turns_0, bool mirrored_0)
{
    float2 s_0 = q_0;
    if(turns_0 == int(1))
    {
        s_0 = float2(q_0.y, 1.0f - q_0.x);
    }
    else
    {
        if(turns_0 == int(2))
        {
            s_0 = float2(1.0f - q_0.x, 1.0f - q_0.y);
        }
        else
        {
            if(turns_0 == int(3))
            {
                s_0 = float2(1.0f - q_0.y, q_0.x);
            }
        }
    }
    if(mirrored_0)
    {
        s_0[0] = 1.0f - s_0.x;
    }
    return s_0;
}

float srgbDecode_0(float e_0)
{
    float a_0 = abs(e_0);
    float v_0;
    if(a_0 <= 0.040449999272823334f)
    {
        v_0 = a_0 / 12.920000076293945f;
    }
    else
    {
        v_0 = pow((a_0 + 0.054999999701976776f) / 1.0549999475479126f, 2.4000000953674316f);
    }
    if(e_0 < 0.0f)
    {
        v_0 = - v_0;
    }
    else
    {
    }
    return v_0;
}

float srgbEncode_0(float v_1)
{
    float a_1 = abs(v_1);
    float e_1;
    if(a_1 <= 0.0031308000907301903f)
    {
        e_1 = a_1 * 12.920000076293945f;
    }
    else
    {
        e_1 = 1.0549999475479126f * pow(a_1, 0.4166666567325592f) - 0.054999999701976776f;
    }
    if(v_1 < 0.0f)
    {
        e_1 = - e_1;
    }
    else
    {
    }
    return e_1;
}

float nitsToPq_0(float nits_0)
{
    float y_0 = pow(clamp(nits_0 / 10000.0f, 0.0f, 1.0f), 0.1593017578125f);
    return pow((0.8359375f + 18.8515625f * y_0) / (1.0f + 18.6875f * y_0), 78.84375f);
}

struct Varyings_0
{
    float4 position_0 : SV_Position;
    float2 q_1 : TEXEL;
};

float4 present(Varyings_0 v_2) : SV_TARGET
{
    float4 _S1 = plane0_texture_0.SampleLevel(plane0_sampler_0, uniforms_0.map_0.xy + unturn_0(v_2.q_1, int(uniforms_0.chroma_0.w) & int(3), false) * uniforms_0.map_0.zw, 0.0f);
    int encoding_0 = int(uniforms_0.tone_0.x);
    if(encoding_0 == int(3))
    {
        return _S1;
    }
    if(encoding_0 == int(4))
    {
        float _S2 = _S1.w;
        float a_2;
        if(_S2 > 0.0f)
        {
            a_2 = _S2;
        }
        else
        {
            a_2 = 1.0f;
        }
        float3 c_0 = _S1.xyz / a_2;
        float3 l_0 = float3(srgbDecode_0(c_0.x), srgbDecode_0(c_0.y), srgbDecode_0(c_0.z));
        float3 p3_0 = saturate(float3(dot(float3(0.82246202230453491f, 0.17753799259662628f, 0.0f), l_0), dot(float3(0.033194199204444885f, 0.96680581569671631f, 0.0f), l_0), dot(float3(0.017082599923014641f, 0.072397403419017792f, 0.91052001714706421f), l_0)));
        return float4(float3(srgbEncode_0(p3_0.x), srgbEncode_0(p3_0.y), srgbEncode_0(p3_0.z)) * a_2, _S2);
    }
    float3 light_0 = float3(srgbDecode_0(_S1.x), srgbDecode_0(_S1.y), srgbDecode_0(_S1.z));
    float white_0 = uniforms_0.extra_0.x;
    if(encoding_0 == int(0))
    {
        return float4(light_0 * (white_0 / 80.0f), _S1.w);
    }
    else
    {
        if(encoding_0 == int(1))
        {
            return float4(light_0, _S1.w);
        }
    }
    float3 nits_1 = max(float3(dot(float3(0.62740391492843628f, 0.32928299903869629f, 0.043313100934028625f), light_0), dot(float3(0.069097302854061127f, 0.9195404052734375f, 0.011362300254404545f), light_0), dot(float3(0.016391400247812271f, 0.088013298809528351f, 0.89559531211853027f), light_0)), (float3)0.0f) * white_0;
    return float4(nitsToPq_0(nits_1.x), nitsToPq_0(nits_1.y), nitsToPq_0(nits_1.z), _S1.w);
}

