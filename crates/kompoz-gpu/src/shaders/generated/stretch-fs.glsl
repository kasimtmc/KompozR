#version 300 es
precision mediump float;
precision highp int;

layout(std140) uniform Uniforms_std430
{
    highp vec4 toClip;
    highp vec4 local;
    highp vec4 source;
    highp vec4 edges;
    highp float uMaxStretchIntensity;
    highp float uStretchAffectedDistX;
    highp float uStretchAffectedDistY;
    highp float uDistanceStretchedX;
    highp float uDistanceStretchedY;
    highp float uInverseDistanceStretchedX;
    highp float uInverseDistanceStretchedY;
    highp float uDistDiffX;
    highp float uDistDiffY;
    highp float uScrollX;
    highp float uScrollY;
    highp float uOverscrollX;
    highp float uOverscrollY;
    highp float viewportWidth;
    highp float viewportHeight;
    highp float uInterpolationStrength;
} uniforms;

uniform highp sampler2D kz_texture0;

in highp vec2 kz_v0;
layout(location = 0) out highp vec4 entryPointParam_fs;

highp float easeIn(highp float t, highp float d)
{
    return t * d;
}

highp float computeOverscrollStart(highp float inPos, highp float overscroll, highp float uStretchAffectedDist, highp float uInverseStretchAffectedDist, highp float distanceStretched, highp float interpolationStrength)
{
    highp float offsetPos = uStretchAffectedDist - inPos;
    return distanceStretched - (offsetPos / (1.0 + (overscroll * mix(1.0, easeIn(offsetPos, uInverseStretchAffectedDist), interpolationStrength))));
}

highp float computeOverscrollEnd(highp float inPos, highp float overscroll, highp float reverseStretchDist, highp float uStretchAffectedDist, highp float uInverseStretchAffectedDist, highp float distanceStretched, highp float interpolationStrength, highp float viewportDimension)
{
    highp float offsetPos = inPos - reverseStretchDist;
    return viewportDimension - (distanceStretched - (offsetPos / (1.0 + ((-overscroll) * mix(1.0, easeIn(offsetPos, uInverseStretchAffectedDist), interpolationStrength)))));
}

highp float computeOverscroll(highp float inPos, highp float overscroll, highp float uStretchAffectedDist, highp float uInverseStretchAffectedDist, highp float distanceStretched, highp float distanceDiff, highp float interpolationStrength, highp float viewportDimension)
{
    if (overscroll > 0.0)
    {
        if (inPos <= uStretchAffectedDist)
        {
            return computeOverscrollStart(inPos, overscroll, uStretchAffectedDist, uInverseStretchAffectedDist, distanceStretched, interpolationStrength);
        }
        else
        {
            return distanceDiff + inPos;
        }
    }
    else
    {
        if (overscroll < 0.0)
        {
            highp float stretchAffectedDist = viewportDimension - uStretchAffectedDist;
            if (inPos >= stretchAffectedDist)
            {
                return computeOverscrollEnd(inPos, overscroll, stretchAffectedDist, uStretchAffectedDist, uInverseStretchAffectedDist, distanceStretched, interpolationStrength, viewportDimension);
            }
            else
            {
                return (-distanceDiff) + inPos;
            }
        }
        else
        {
            return inPos;
        }
    }
}

highp vec4 eval(highp vec2 coord)
{
    highp vec4 _211 = textureLod(kz_texture0, clamp((coord * uniforms.source.xy) + uniforms.source.zw, uniforms.edges.xy, uniforms.edges.zw), 0.0);
    return _211;
}

void main()
{
    highp vec2 _30 = ((floor(kz_v0) + vec2(0.5)) * uniforms.local.xy) + uniforms.local.zw;
    highp vec2 coord = _30;
    coord.x = computeOverscroll(_30.x + uniforms.uScrollX, uniforms.uOverscrollX, uniforms.uStretchAffectedDistX, uniforms.uInverseDistanceStretchedX, uniforms.uDistanceStretchedX, uniforms.uDistDiffX, uniforms.uInterpolationStrength, uniforms.viewportWidth);
    coord.y = computeOverscroll(_30.y + uniforms.uScrollY, uniforms.uOverscrollY, uniforms.uStretchAffectedDistY, uniforms.uInverseDistanceStretchedY, uniforms.uDistanceStretchedY, uniforms.uDistDiffY, uniforms.uInterpolationStrength, uniforms.viewportHeight);
    entryPointParam_fs = eval(coord);
}

