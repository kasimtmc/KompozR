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
static const float2  corners_0[6] = { float2(0.0f, 0.0f), float2(1.0f, 0.0f), float2(1.0f, 1.0f), float2(0.0f, 0.0f), float2(1.0f, 1.0f), float2(0.0f, 1.0f) };
struct Varyings_0
{
    float4 position_0 : SV_Position;
    float2 texel_0 : TEXEL;
};

struct Instance_0
{
    float4 rect_0 : KZ0;
};

Varyings_0 vs(Instance_0 instance_0, uint vertex_0 : SV_VertexID)
{
    float2 p_0 = lerp(instance_0.rect_0.xy, instance_0.rect_0.zw, corners_0[vertex_0 % 6U]);
    Varyings_0 out_0;
    out_0.position_0 = float4(p_0 * uniforms_0.toClip_0.xy + uniforms_0.toClip_0.zw, 0.0f, 1.0f);
    out_0.texel_0 = p_0;
    return out_0;
}

