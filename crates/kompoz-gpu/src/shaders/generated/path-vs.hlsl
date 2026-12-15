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
};

cbuffer uniforms_0 : register(b0)
{
    Uniforms_0 uniforms_0;
}
static const float2  corners_0[6] = { float2(0.0f, 0.0f), float2(1.0f, 0.0f), float2(1.0f, 1.0f), float2(0.0f, 0.0f), float2(1.0f, 1.0f), float2(0.0f, 1.0f) };
struct Varyings_0
{
    float4 position_0 : SV_Position;
    nointerpolation float4 edge_0 : EDGE;
    nointerpolation float aliased_0 : ALIASED;
    nointerpolation float2 offset_0 : OFFSET;
};

struct Instance_0
{
    float4 edge_1 : KZ0;
    float4 region_0 : KZ1;
    float4 mode_0 : KZ2;
};

Varyings_0 vs(Instance_0 instance_0, uint vertex_0 : SV_VertexID)
{
    uint _S1 = vertex_0 % 6U;
    float2 offset_1 = instance_0.mode_0.yz;
    float _S2 = instance_0.edge_1.y;
    float _S3 = instance_0.edge_1.w;
    float _S4 = offset_1.y;
    float4 _S5 = float4(max(float2(floor(min(instance_0.edge_1.x, instance_0.edge_1.z)) + offset_1.x, floor(min(_S2, _S3)) + _S4), instance_0.region_0.xy), min(float2(instance_0.region_0.z, ceil(max(_S2, _S3)) + _S4), instance_0.region_0.zw));
    float4 quad_0 = _S5;
    quad_0.zw = max(_S5.zw, _S5.xy);
    Varyings_0 out_0;
    out_0.position_0 = float4(lerp(quad_0.xy, quad_0.zw, corners_0[_S1]) * uniforms_0.toClip_0.xy + uniforms_0.toClip_0.zw, 0.0f, 1.0f);
    out_0.edge_0 = instance_0.edge_1;
    out_0.offset_0 = offset_1;
    out_0.aliased_0 = instance_0.mode_0.x;
    return out_0;
}

