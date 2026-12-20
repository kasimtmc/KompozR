#include <metal_stdlib>
#include <metal_math>
#include <metal_texture>
using namespace metal;
constant array<float2, int(6)> corners_0 = { { float2(0.0f, 0.0f), float2(1.0f, 0.0f), float2(1.0f, 1.0f), float2(0.0f, 0.0f), float2(1.0f, 1.0f), float2(0.0f, 1.0f) } };
struct vs_Result_0
{
    float4 position_0 [[position]];
    float2 q_0 [[user(TEXEL)]];
};

struct vertexInput_0
{
    float4 rect_0 [[attribute(0)]];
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

struct Varyings_0
{
    float4 position_1;
    float2 q_1;
};

[[vertex]] vs_Result_0 vs(vertexInput_0 _S1 [[stage_in]], uint vertex_0 [[vertex_id]], Uniforms_0 constant* uniforms_0 [[buffer(0)]])
{
    uint _S2 = vertex_0 % 6U;
    thread Varyings_0 out_0;
    (&out_0)->position_1 = float4(mix(_S1.rect_0.xy, _S1.rect_0.zw, corners_0[_S2]) * uniforms_0->toClip_0.xy + uniforms_0->toClip_0.zw, 0.0f, 1.0f);
    (&out_0)->q_1 = corners_0[_S2];
    thread vs_Result_0 _S3;
    (&_S3)->position_0 = out_0.position_1;
    (&_S3)->q_0 = out_0.q_1;
    return _S3;
}

