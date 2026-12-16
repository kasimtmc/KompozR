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
static const float2  corners_0[6] = { float2(0.0f, 0.0f), float2(1.0f, 0.0f), float2(1.0f, 1.0f), float2(0.0f, 0.0f), float2(1.0f, 1.0f), float2(0.0f, 1.0f) };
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

Varyings_0 vs(Instance_0 instance_0, uint vertex_0 : SV_VertexID)
{
    uint _S1 = vertex_0 % 6U;
    float2 local_1 = lerp(instance_0.bounds_0.xy, instance_0.bounds_0.zw, corners_0[_S1]);
    float3x3 m_0 = float3x3(instance_0.xform_0.x, instance_0.xform_0.z, instance_0.extra_0.x, instance_0.xform_0.y, instance_0.xform_0.w, instance_0.extra_0.y, instance_0.projection_0.x, instance_0.projection_0.y, instance_0.projection_0.z);
    float3 placed_0 = mul(m_0, float3(local_1, 1.0f));
    float _S2 = placed_0.z;
    float3 placed_1;
    float2 local_2;
    if(_S2 > 0.0f)
    {
        float2 snapped_0 = round(placed_0.xy / _S2 * 16.0f) / 16.0f;
        float3 back_0 = cross(m_0[1], m_0[2]) * snapped_0.x + cross(m_0[2], m_0[0]) * snapped_0.y + cross(m_0[0], m_0[1]);
        float _S3 = back_0.z;
        if((abs(_S3)) > 9.99999968265522539e-21f)
        {
            float2 local_3 = back_0.xy / _S3;
            placed_1 = mul(m_0, float3(local_3, 1.0f));
            local_2 = local_3;
        }
        else
        {
            placed_1 = placed_0;
            local_2 = local_1;
        }
    }
    else
    {
        placed_1 = placed_0;
        local_2 = local_1;
    }
    Varyings_0 out_0;
    float _S4 = placed_1.z;
    out_0.position_0 = float4((placed_1.xy - uniforms_0.origin_0.xy * _S4) * uniforms_0.toClip_0.xy + _S4 * uniforms_0.toClip_0.zw, 0.0f, _S4);
    out_0.local_0 = local_2;
    out_0.w_0 = _S4;
    out_0.move_0 = float2(m_0[0].z, m_0[1].z);
    int kind_0 = int(instance_0.extra_0.z + 0.5f);
    bool flat_0;
    if(kind_0 == int(5))
    {
        flat_0 = true;
    }
    else
    {
        flat_0 = kind_0 == int(6);
    }
    float2 across_0;
    if(flat_0)
    {
        across_0 = (local_2 - instance_0.shape_1.xy) / (instance_0.shape_1.zw - instance_0.shape_1.xy);
    }
    else
    {
        across_0 = corners_0[_S1];
    }
    out_0.texcoord_0 = lerp(instance_0.uv_1.xy, instance_0.uv_1.zw, across_0);
    float4 _S5 = float4(0.0f, 0.0f, 0.0f, 0.0f);
    out_0.vertexColor_0 = _S5;
    out_0.shape_0 = instance_0.shape_1;
    out_0.radii_0 = instance_0.radii_1;
    out_0.color_0 = instance_0.color_1;
    out_0.params_0 = instance_0.params_1;
    out_0.uv_0 = instance_0.uv_1;
    out_0.kindFlags_0 = instance_0.extra_0.zw;
    out_0.paint_0 = instance_0.paint_1;
    out_0.gradient_0 = instance_0.gradient_1;
    out_0.filter_0 = instance_0.filter_1;
    float det_0 = instance_0.xform_0.x * instance_0.xform_0.w - instance_0.xform_0.z * instance_0.xform_0.y;
    if((instance_0.projection_0.x) == 0.0f)
    {
        flat_0 = (instance_0.projection_0.y) == 0.0f;
    }
    else
    {
        flat_0 = false;
    }
    if(flat_0)
    {
        flat_0 = (abs(det_0)) > 9.99999968265522539e-21f;
    }
    else
    {
        flat_0 = false;
    }
    float4 a_0;
    if(flat_0)
    {
        a_0 = float4(instance_0.xform_0.w, - instance_0.xform_0.y, - instance_0.xform_0.z, instance_0.xform_0.x) / det_0;
    }
    else
    {
        a_0 = _S5;
    }
    out_0.steps_0 = a_0;
    int flags_0 = int(instance_0.extra_0.w + 0.5f);
    if(flat_0)
    {
        flat_0 = (instance_0.filter_1.x) == 0.0f;
    }
    else
    {
        flat_0 = false;
    }
    bool plain_0;
    if(flat_0)
    {
        plain_0 = (instance_0.filter_1.z) == 0.0f;
    }
    else
    {
        plain_0 = false;
    }
    bool solid_0;
    if(kind_0 == int(0))
    {
        solid_0 = int(instance_0.paint_1.x + 0.5f) == int(0);
    }
    else
    {
        solid_0 = false;
    }
    bool texels_1;
    if(kind_0 == int(7))
    {
        texels_1 = (flags_0 & int(9)) == int(0);
    }
    else
    {
        texels_1 = false;
    }
    out_0.inside_0 = float4(2.0f, 2.0f, 2.0f, 2.0f);
    if(plain_0)
    {
        if(solid_0)
        {
            flat_0 = true;
        }
        else
        {
            flat_0 = texels_1;
        }
    }
    else
    {
        flat_0 = false;
    }
    if(flat_0)
    {
        float2 reach_0 = 0.5f * float2(abs(out_0.steps_0.x) + abs(out_0.steps_0.z), abs(out_0.steps_0.y) + abs(out_0.steps_0.w));
        float _S6 = max(max(instance_0.radii_1.x, instance_0.radii_1.y), max(instance_0.radii_1.z, instance_0.radii_1.w));
        float _S7 = reach_0.x;
        float _S8 = reach_0.y;
        float2 inA_0 = float2(max(_S7, _S6), _S8);
        float2 inB_0 = float2(_S7, max(_S8, _S6));
        float2 _S9 = instance_0.shape_1.xy;
        float2 _S10 = instance_0.shape_1.zw;
        float4 a_1 = float4(_S9 + inA_0, _S10 - inA_0);
        float4 b_0 = float4(_S9 + inB_0, _S10 - inB_0);
        float4 b_1;
        if(texels_1)
        {
            float4 within_0 = float4(instance_0.params_1.xy + 0.5f, instance_0.params_1.zw - 0.5f);
            float2 _S11 = within_0.xy;
            float2 _S12 = within_0.zw;
            float4 a_2 = float4(max(a_1.xy, _S11), min(a_1.zw, _S12));
            float4 b_2 = float4(max(b_0.xy, _S11), min(b_0.zw, _S12));
            out_0.texcoord_0 = (local_2 - instance_0.params_1.xy) * instance_0.uv_1.zw;
            a_0 = a_2;
            b_1 = b_2;
        }
        else
        {
            a_0 = a_1;
            b_1 = b_0;
        }
        float2 _S13 = a_0.zw;
        float2 _S14 = a_0.xy;
        if(all(_S13 > _S14))
        {
            out_0.inside_0.xy = (local_2 - (_S14 + _S13) * 0.5f) / ((_S13 - _S14) * 0.5f);
        }
        float2 _S15 = b_1.zw;
        float2 _S16 = b_1.xy;
        if(all(_S15 > _S16))
        {
            out_0.inside_0.zw = (local_2 - (_S16 + _S15) * 0.5f) / ((_S15 - _S16) * 0.5f);
        }
    }
    return out_0;
}

