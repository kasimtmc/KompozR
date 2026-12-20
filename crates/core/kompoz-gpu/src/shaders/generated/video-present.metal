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
    return e_1;
}

float nitsToPq_0(float nits_0)
{
    float y_0 = pow(clamp(nits_0 / 10000.0f, 0.0f, 1.0f), 0.1593017578125f);
    return pow((0.8359375f + 18.8515625f * y_0) / (1.0f + 18.6875f * y_0), 78.84375f);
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
};

[[fragment]] pixelOutput_0 present(pixelInput_0 _S1 [[stage_in]], float4 position_0 [[position]], Uniforms_0 constant* uniforms_1 [[buffer(0)]], texture2d<float, access::sample> plane0_texture_1 [[texture(0)]], sampler plane0_sampler_1 [[sampler(0)]])
{
    thread KernelContext_0 kernelContext_0;
    (&kernelContext_0)->uniforms_0 = uniforms_1;
    (&kernelContext_0)->plane0_texture_0 = plane0_texture_1;
    (&kernelContext_0)->plane0_sampler_0 = plane0_sampler_1;
    float4 _S2 = ((plane0_texture_1).sample((plane0_sampler_1), (uniforms_1->map_0.xy + unturn_0(_S1.q_1, int(uniforms_1->chroma_0.w) & int(3), false) * uniforms_1->map_0.zw), level((0.0f))));
    int encoding_0 = int(uniforms_1->tone_0.x);
    if(encoding_0 == int(3))
    {
        pixelOutput_0 _S3 = { _S2 };
        return _S3;
    }
    if(encoding_0 == int(4))
    {
        float _S4 = _S2.w;
        float a_2;
        if(_S4 > 0.0f)
        {
            a_2 = _S4;
        }
        else
        {
            a_2 = 1.0f;
        }
        float3 c_0 = _S2.xyz / float3(a_2) ;
        float3 l_0 = float3(srgbDecode_0(c_0.x), srgbDecode_0(c_0.y), srgbDecode_0(c_0.z));
        float3 p3_0 = saturate(float3(dot(float3(0.82246202230453491f, 0.17753799259662628f, 0.0f), l_0), dot(float3(0.033194199204444885f, 0.96680581569671631f, 0.0f), l_0), dot(float3(0.017082599923014641f, 0.072397403419017792f, 0.91052001714706421f), l_0)));
        pixelOutput_0 _S5 = { float4(float3(srgbEncode_0(p3_0.x), srgbEncode_0(p3_0.y), srgbEncode_0(p3_0.z)) * float3(a_2) , _S4) };
        return _S5;
    }
    float3 light_0 = float3(srgbDecode_0(_S2.x), srgbDecode_0(_S2.y), srgbDecode_0(_S2.z));
    float white_0 = (&kernelContext_0)->uniforms_0->extra_0.x;
    if(encoding_0 == int(0))
    {
        pixelOutput_0 _S6 = { float4(light_0 * float3((white_0 / 80.0f)) , _S2.w) };
        return _S6;
    }
    else
    {
        if(encoding_0 == int(1))
        {
            pixelOutput_0 _S7 = { float4(light_0, _S2.w) };
            return _S7;
        }
    }
    float3 nits_1 = max(float3(dot(float3(0.62740391492843628f, 0.32928299903869629f, 0.043313100934028625f), light_0), dot(float3(0.069097302854061127f, 0.9195404052734375f, 0.011362300254404545f), light_0), dot(float3(0.016391400247812271f, 0.088013298809528351f, 0.89559531211853027f), light_0)), float3(0.0f) ) * float3(white_0) ;
    pixelOutput_0 _S8 = { float4(nitsToPq_0(nits_1.x), nitsToPq_0(nits_1.y), nitsToPq_0(nits_1.z), _S2.w) };
    return _S8;
}

