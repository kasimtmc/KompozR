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
    float4 texels_0;
    float4 blend_0;
    float4 origin_0;
};

cbuffer uniforms_0 : register(b0)
{
    Uniforms_0 uniforms_0;
}
struct Varyings_0
{
    float4 position_0 : SV_Position;
    float2 local_0 : LOCAL;
    float w_0 : DEPTH_W;
    float2 texcoord_0 : TEXCOORD;
    float4 vertexColor_0 : VERTEXCOLOR;
    nointerpolation float4 shape_0 : SHAPE;
    nointerpolation float4 radii_0 : RADII;
    nointerpolation float4 color_0 : COLOR;
    nointerpolation float4 params_0 : PARAMS;
    nointerpolation float4 uv_0 : UV;
    nointerpolation float2 kindFlags_0 : KIND;
    nointerpolation float4 paint_0 : PAINT;
    nointerpolation float4 gradient_0 : GRADIENT;
    nointerpolation float4 filter_0 : FILTER;
    nointerpolation float4 steps_0 : STEPS;
    nointerpolation float2 move_0 : MOVE;
    float4 inside_0 : INSIDE;
};

struct Instance_0
{
    float4 bounds_0 : KZ0;
    float4 shape_1 : KZ1;
    float4 radii_1 : KZ2;
    float4 color_1 : KZ3;
    float4 params_1 : KZ4;
    float4 uv_1 : KZ5;
    float4 xform_0 : KZ6;
    float4 extra_0 : KZ7;
    float4 paint_1 : KZ8;
    float4 gradient_1 : KZ9;
    float4 filter_1 : KZ10;
    float4 projection_0 : KZ11;
};

Varyings_0 vsMesh(Instance_0 instance_0, uint vertex_0 : SV_VertexID)
{
    int i_0 = int(vertex_0 % 3U);
    bool _S1 = i_0 == int(0);
    float3 placed_0;
    if(_S1)
    {
        placed_0 = instance_0.bounds_0.xyz;
    }
    else
    {
        if(i_0 == int(1))
        {
            placed_0 = float3(instance_0.bounds_0.w, instance_0.shape_1.xy);
        }
        else
        {
            placed_0 = float3(instance_0.shape_1.zw, instance_0.radii_1.x);
        }
    }
    float2 texcoord_1;
    if(_S1)
    {
        texcoord_1 = instance_0.radii_1.yz;
    }
    else
    {
        if(i_0 == int(1))
        {
            texcoord_1 = float2(instance_0.radii_1.w, instance_0.uv_1.x);
        }
        else
        {
            texcoord_1 = instance_0.uv_1.yz;
        }
    }
    Varyings_0 out_0;
    float _S2 = placed_0.z;
    out_0.position_0 = float4((placed_0.xy - uniforms_0.origin_0.xy * _S2) * uniforms_0.toClip_0.xy + _S2 * uniforms_0.toClip_0.zw, 0.0f, _S2);
    float2 _S3 = float2(0.0f, 0.0f);
    out_0.local_0 = _S3;
    out_0.w_0 = _S2;
    out_0.move_0 = _S3;
    out_0.texcoord_0 = texcoord_1;
    float4 _S4;
    if(_S1)
    {
        _S4 = instance_0.xform_0;
    }
    else
    {
        if(i_0 == int(1))
        {
            _S4 = instance_0.extra_0;
        }
        else
        {
            _S4 = instance_0.projection_0;
        }
    }
    out_0.vertexColor_0 = _S4;
    float4 _S5 = float4(0.0f, 0.0f, 0.0f, 0.0f);
    out_0.shape_0 = _S5;
    out_0.radii_0 = _S5;
    out_0.color_0 = instance_0.color_1;
    out_0.params_0 = instance_0.params_1;
    out_0.uv_0 = _S5;
    out_0.kindFlags_0 = float2(10.0f, 0.0f);
    out_0.paint_0 = instance_0.paint_1;
    out_0.gradient_0 = instance_0.gradient_1;
    out_0.filter_0 = instance_0.filter_1;
    out_0.steps_0 = _S5;
    out_0.inside_0 = float4(2.0f, 2.0f, 2.0f, 2.0f);
    return out_0;
}

