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
    float4 local_0;
    float4 source_0;
    float4 edges_0;
    float uMaxStretchIntensity_0;
    float uStretchAffectedDistX_0;
    float uStretchAffectedDistY_0;
    float uDistanceStretchedX_0;
    float uDistanceStretchedY_0;
    float uInverseDistanceStretchedX_0;
    float uInverseDistanceStretchedY_0;
    float uDistDiffX_0;
    float uDistDiffY_0;
    float uScrollX_0;
    float uScrollY_0;
    float uOverscrollX_0;
    float uOverscrollY_0;
    float viewportWidth_0;
    float viewportHeight_0;
    float uInterpolationStrength_0;
};

cbuffer uniforms_0 : register(b0)
{
    Uniforms_0 uniforms_0;
}
Texture2D<float4 > uContentTexture_texture_0 : register(t0);

SamplerState uContentTexture_sampler_0 : register(s0);

float easeIn_0(float t_0, float d_0)
{
    return t_0 * d_0;
}

float computeOverscrollStart_0(float inPos_0, float overscroll_0, float uStretchAffectedDist_0, float uInverseStretchAffectedDist_0, float distanceStretched_0, float interpolationStrength_0)
{
    float offsetPos_0 = uStretchAffectedDist_0 - inPos_0;
    return distanceStretched_0 - offsetPos_0 / (1.0f + overscroll_0 * lerp(1.0f, easeIn_0(offsetPos_0, uInverseStretchAffectedDist_0), interpolationStrength_0));
}

float computeOverscrollEnd_0(float inPos_1, float overscroll_1, float reverseStretchDist_0, float uStretchAffectedDist_1, float uInverseStretchAffectedDist_1, float distanceStretched_1, float interpolationStrength_1, float viewportDimension_0)
{
    float offsetPos_1 = inPos_1 - reverseStretchDist_0;
    return viewportDimension_0 - (distanceStretched_1 - offsetPos_1 / (1.0f + - overscroll_1 * lerp(1.0f, easeIn_0(offsetPos_1, uInverseStretchAffectedDist_1), interpolationStrength_1)));
}

float computeOverscroll_0(float inPos_2, float overscroll_2, float uStretchAffectedDist_2, float uInverseStretchAffectedDist_2, float distanceStretched_2, float distanceDiff_0, float interpolationStrength_2, float viewportDimension_1)
{
    if(overscroll_2 > 0.0f)
    {
        if(inPos_2 <= uStretchAffectedDist_2)
        {
            return computeOverscrollStart_0(inPos_2, overscroll_2, uStretchAffectedDist_2, uInverseStretchAffectedDist_2, distanceStretched_2, interpolationStrength_2);
        }
        else
        {
            return distanceDiff_0 + inPos_2;
        }
    }
    else
    {
        if(overscroll_2 < 0.0f)
        {
            float stretchAffectedDist_0 = viewportDimension_1 - uStretchAffectedDist_2;
            if(inPos_2 >= stretchAffectedDist_0)
            {
                return computeOverscrollEnd_0(inPos_2, overscroll_2, stretchAffectedDist_0, uStretchAffectedDist_2, uInverseStretchAffectedDist_2, distanceStretched_2, interpolationStrength_2, viewportDimension_1);
            }
            else
            {
                return - distanceDiff_0 + inPos_2;
            }
        }
        else
        {
            return inPos_2;
        }
    }
}

float4 eval_0(float2 coord_0)
{
    return uContentTexture_texture_0.SampleLevel(uContentTexture_sampler_0, clamp(coord_0 * uniforms_0.source_0.xy + uniforms_0.source_0.zw, uniforms_0.edges_0.xy, uniforms_0.edges_0.zw), 0.0f);
}

struct Varyings_0
{
    float4 position_0 : SV_Position;
    float2 texel_0 : TEXEL;
};

float4 fs(Varyings_0 v_0) : SV_TARGET
{
    float2 _S1 = (floor(v_0.texel_0) + 0.5f) * uniforms_0.local_0.xy + uniforms_0.local_0.zw;
    float2 coord_1 = _S1;
    float outV_0 = computeOverscroll_0(_S1.y + uniforms_0.uScrollY_0, uniforms_0.uOverscrollY_0, uniforms_0.uStretchAffectedDistY_0, uniforms_0.uInverseDistanceStretchedY_0, uniforms_0.uDistanceStretchedY_0, uniforms_0.uDistDiffY_0, uniforms_0.uInterpolationStrength_0, uniforms_0.viewportHeight_0);
    coord_1[0] = computeOverscroll_0(_S1.x + uniforms_0.uScrollX_0, uniforms_0.uOverscrollX_0, uniforms_0.uStretchAffectedDistX_0, uniforms_0.uInverseDistanceStretchedX_0, uniforms_0.uDistanceStretchedX_0, uniforms_0.uDistDiffX_0, uniforms_0.uInterpolationStrength_0, uniforms_0.viewportWidth_0);
    coord_1[1] = outV_0;
    return eval_0(coord_1);
}

