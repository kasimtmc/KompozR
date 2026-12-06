#include <metal_stdlib>
#include <metal_math>
#include <metal_texture>
using namespace metal;
float2 unturn_0(float2 q_0, int turns_0, bool mirrored_0)
{
    thread float2 s_0 = q_0;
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
        s_0.x = 1.0f - s_0.x;
    }
    return s_0;
}

float pqToNits_0(float e_0)
{
    float p_0 = pow(clamp(e_0, 0.0f, 1.0f), 0.012683313339948654f);
    return 10000.0f * pow(max(p_0 - 0.8359375f, 0.0f) / (18.8515625f - 18.6875f * p_0), 6.2773947715759277f);
}

float hlgToScene_0(float e_1)
{
    float _S1 = max(e_1, 0.0f);
    float _S2;
    if(_S1 <= 0.5f)
    {
        _S2 = _S1 * _S1 / 3.0f;
    }
    else
    {
        _S2 = (exp((_S1 - 0.55991071462631226f) / 0.1788327693939209f) + 0.28466892242431641f) / 12.0f;
    }
    return _S2;
}

float3 primariesTo709_0(float3 c_0, int primaries_0)
{
    if(primaries_0 == int(1))
    {
        return float3(dot(float3(1.6604909896850586f, -0.58764111995697021f, -0.072849899530410767f), c_0), dot(float3(-0.12455049902200699f, 1.1328998804092407f, -0.0083494000136852264f), c_0), dot(float3(-0.018150800839066505f, -0.10057889670133591f, 1.1187297105789185f), c_0));
    }
    else
    {
        if(primaries_0 == int(2))
        {
            return float3(dot(float3(1.2249401807785034f, -0.22494019567966461f, 0.0f), c_0), dot(float3(-0.04205700010061264f, 1.0420570373535156f, 0.0f), c_0), dot(float3(-0.019637599587440491f, -0.078635998070240021f, 1.0982736349105835f), c_0));
        }
        else
        {
            if(primaries_0 == int(3))
            {
                return float3(dot(float3(0.93954211473464966f, 0.050181400030851364f, 0.010276599787175655f), c_0), dot(float3(0.017772199586033821f, 0.96579289436340332f, 0.016434900462627411f), c_0), dot(float3(-0.0016216000076383352f, -0.0043696998618543148f, 1.0059913396835327f), c_0));
            }
            else
            {
                if(primaries_0 == int(4))
                {
                    return float3(dot(float3(1.0440431833267212f, -0.044043198227882385f, 0.0f), c_0), c_0.y, dot(float3(0.0f, 0.011793400160968304f, 0.98820662498474121f), c_0));
                }
            }
        }
    }
    return c_0;
}

float nitsToPq_0(float nits_0)
{
    float y_0 = pow(clamp(nits_0 / 10000.0f, 0.0f, 1.0f), 0.1593017578125f);
    return pow((0.8359375f + 18.8515625f * y_0) / (1.0f + 18.6875f * y_0), 78.84375f);
}

float eetf_0(float nits_1, float peak_0, float target_0)
{
    if(peak_0 <= target_0)
    {
        return min(nits_1, target_0);
    }
    float pqPeak_0 = nitsToPq_0(peak_0);
    float e1_0 = nitsToPq_0(nits_1) / pqPeak_0;
    float maxLum_0 = nitsToPq_0(target_0) / pqPeak_0;
    float ks_0 = 1.5f * maxLum_0 - 0.5f;
    float e2_0;
    if(e1_0 > ks_0)
    {
        float _S3 = 1.0f - ks_0;
        float t_0 = (e1_0 - ks_0) / _S3;
        float t2_0 = t_0 * t_0;
        float t3_0 = t2_0 * t_0;
        float _S4 = 3.0f * t2_0;
        e2_0 = (2.0f * t3_0 - _S4 + 1.0f) * ks_0 + (t3_0 - 2.0f * t2_0 + t_0) * _S3 + (-2.0f * t3_0 + _S4) * maxLum_0;
    }
    else
    {
        e2_0 = e1_0;
    }
    return pqToNits_0(min(e2_0, 1.0f) * pqPeak_0);
}

float srgbEncode_0(float v_0)
{
    float a_0 = abs(v_0);
    float e_2;
    if(a_0 <= 0.0031308000907301903f)
    {
        e_2 = a_0 * 12.920000076293945f;
    }
    else
    {
        e_2 = 1.0549999475479126f * pow(a_0, 0.4166666567325592f) - 0.054999999701976776f;
    }
    if(v_0 < 0.0f)
    {
        e_2 = - e_2;
    }
    return e_2;
}

struct pixelOutput_0
{
    float4 output_0 [[color(0)]];
};

struct pixelInput_0
{
    float2 q_1 [[user(TEXEL)]];
};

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

struct KernelContext_0
{
    Uniforms_0 constant* uniforms_0;
    texture2d<float, access::sample> plane0_texture_0;
    sampler plane0_sampler_0;
    texture2d<float, access::sample> plane1_texture_0;
    sampler plane1_sampler_0;
    texture2d<float, access::sample> plane2_texture_0;
    sampler plane2_sampler_0;
};

[[fragment]] pixelOutput_0 fs(pixelInput_0 _S5 [[stage_in]], float4 position_0 [[position]], Uniforms_0 constant* uniforms_1 [[buffer(0)]], texture2d<float, access::sample> plane0_texture_1 [[texture(0)]], sampler plane0_sampler_1 [[sampler(0)]], texture2d<float, access::sample> plane1_texture_1 [[texture(1)]], sampler plane1_sampler_1 [[sampler(1)]], texture2d<float, access::sample> plane2_texture_1 [[texture(2)]], sampler plane2_sampler_1 [[sampler(2)]])
{
    thread KernelContext_0 kernelContext_0;
    (&kernelContext_0)->uniforms_0 = uniforms_1;
    (&kernelContext_0)->plane0_texture_0 = plane0_texture_1;
    (&kernelContext_0)->plane0_sampler_0 = plane0_sampler_1;
    (&kernelContext_0)->plane1_texture_0 = plane1_texture_1;
    (&kernelContext_0)->plane1_sampler_0 = plane1_sampler_1;
    (&kernelContext_0)->plane2_texture_0 = plane2_texture_1;
    (&kernelContext_0)->plane2_sampler_0 = plane2_sampler_1;
    int planes_0 = int(uniforms_1->chroma_0.z);
    int orientation_0 = int(uniforms_1->chroma_0.w);
    float2 uv_0 = uniforms_1->map_0.xy + unturn_0(_S5.q_1, orientation_0 & int(3), (orientation_0 & int(4)) != int(0)) * uniforms_1->map_0.zw;
    thread float3 ycbcr_0;
    float alpha_0;
    if(planes_0 == int(1))
    {
        float4 _S6 = (((&kernelContext_0)->plane0_texture_0).sample(((&kernelContext_0)->plane0_sampler_0), (uv_0), level((0.0f))));
        ycbcr_0 = _S6.xyz;
        alpha_0 = _S6.w;
    }
    else
    {
        float2 cuv_0 = uv_0 + uniforms_1->chroma_0.xy;
        ycbcr_0.x = (((&kernelContext_0)->plane0_texture_0).sample(((&kernelContext_0)->plane0_sampler_0), (uv_0), level((0.0f)))).x;
        if(planes_0 == int(2))
        {
            ycbcr_0.yz = (((&kernelContext_0)->plane1_texture_0).sample(((&kernelContext_0)->plane1_sampler_0), (cuv_0), level((0.0f)))).xy;
        }
        else
        {
            ycbcr_0.y = (((&kernelContext_0)->plane1_texture_0).sample(((&kernelContext_0)->plane1_sampler_0), (cuv_0), level((0.0f)))).x;
            ycbcr_0.z = (((&kernelContext_0)->plane2_texture_0).sample(((&kernelContext_0)->plane2_sampler_0), (cuv_0), level((0.0f)))).x;
        }
        alpha_0 = 1.0f;
    }
    float3 rgb_0 = float3(dot((&kernelContext_0)->uniforms_0->rowR_0.xyz, ycbcr_0) + (&kernelContext_0)->uniforms_0->rowR_0.w, dot((&kernelContext_0)->uniforms_0->rowG_0.xyz, ycbcr_0) + (&kernelContext_0)->uniforms_0->rowG_0.w, dot((&kernelContext_0)->uniforms_0->rowB_0.xyz, ycbcr_0) + (&kernelContext_0)->uniforms_0->rowB_0.w);
    int transfer_0 = int((&kernelContext_0)->uniforms_0->tone_0.x);
    bool hdrTarget_0 = ((&kernelContext_0)->uniforms_0->extra_0.y) > 0.5f;
    if(transfer_0 == int(0))
    {
        pixelOutput_0 _S7 = { float4(clamp(rgb_0, float3(0.0f) , float3(1.0f) ), alpha_0) };
        return _S7;
    }
    float white_0 = (&kernelContext_0)->uniforms_0->extra_0.x;
    bool _S8 = transfer_0 == int(1);
    float3 light_0;
    if(_S8)
    {
        light_0 = pow(clamp(rgb_0, float3(0.0f) , float3(1.0f) ), float3(2.4000000953674316f) );
    }
    else
    {
        if(transfer_0 == int(2))
        {
            float3 c_1 = clamp(rgb_0, float3(0.0f) , float3(1.0f) );
            light_0 = float3(pqToNits_0(c_1.x), pqToNits_0(c_1.y), pqToNits_0(c_1.z)) / float3(white_0) ;
        }
        else
        {
            if(transfer_0 == int(3))
            {
                float lw_0 = (&kernelContext_0)->uniforms_0->extra_0.z;
                float3 c_2 = clamp(rgb_0, float3(0.0f) , float3(1.0f) );
                float3 scene_0 = float3(hlgToScene_0(c_2.x), hlgToScene_0(c_2.y), hlgToScene_0(c_2.z));
                light_0 = scene_0 * float3((lw_0 * pow(max(dot(float3(0.26269999146461487f, 0.67799997329711914f, 0.059300001710653305f), scene_0), 9.99999997475242708e-07f), 1.2000000476837158f + 0.41999998688697815f * log10(lw_0 / 1000.0f) - 1.0f)))  / float3(white_0) ;
            }
            else
            {
                light_0 = rgb_0 * float3((&kernelContext_0)->uniforms_0->extra_0.w) ;
            }
        }
    }
    float3 light_1 = primariesTo709_0(light_0, int((&kernelContext_0)->uniforms_0->tone_0.y));
    if(_S8)
    {
        pixelOutput_0 _S9 = { float4(pow(clamp(light_1, float3(0.0f) , float3(1.0f) ), float3(0.4166666567325592f) ), alpha_0) };
        return _S9;
    }
    float peak_1 = (&kernelContext_0)->uniforms_0->tone_0.z;
    float target_1 = (&kernelContext_0)->uniforms_0->tone_0.w;
    float3 _S10 = float3(0.0f) ;
    float3 _S11 = max(light_1, _S10);
    float m_0 = max(_S11.x, max(_S11.y, _S11.z)) * white_0;
    bool _S12;
    if(m_0 > 0.0f)
    {
        _S12 = peak_1 > target_1;
    }
    else
    {
        _S12 = false;
    }
    float3 positive_0;
    if(_S12)
    {
        positive_0 = _S11 * float3((eetf_0(m_0, peak_1, target_1) / m_0)) ;
    }
    else
    {
        positive_0 = min(_S11, float3((target_1 / white_0)) );
    }
    float3 encoded_0 = float3(srgbEncode_0(positive_0.x), srgbEncode_0(positive_0.y), srgbEncode_0(positive_0.z));
    float3 encoded_1;
    if(!hdrTarget_0)
    {
        encoded_1 = clamp(encoded_0, _S10, float3(1.0f) );
    }
    else
    {
        encoded_1 = encoded_0;
    }
    pixelOutput_0 _S13 = { float4(encoded_1, alpha_0) };
    return _S13;
}

