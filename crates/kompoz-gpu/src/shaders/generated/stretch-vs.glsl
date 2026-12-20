#version 300 es

struct Varyings
{
    vec4 position;
    vec2 texel;
};

const vec2 _29[6] = vec2[](vec2(0.0), vec2(1.0, 0.0), vec2(1.0), vec2(0.0), vec2(1.0), vec2(0.0, 1.0));

layout(std140) uniform Uniforms_std430
{
    vec4 toClip;
    vec4 local;
    vec4 source;
    vec4 edges;
    float uMaxStretchIntensity;
    float uStretchAffectedDistX;
    float uStretchAffectedDistY;
    float uDistanceStretchedX;
    float uDistanceStretchedY;
    float uInverseDistanceStretchedX;
    float uInverseDistanceStretchedY;
    float uDistDiffX;
    float uDistDiffY;
    float uScrollX;
    float uScrollY;
    float uOverscrollX;
    float uOverscrollY;
    float viewportWidth;
    float viewportHeight;
    float uInterpolationStrength;
} uniforms;

layout(location = 0) in vec4 instance_rect;
out vec2 kz_v0;

void main()
{
    vec2 _42 = mix(instance_rect.xy, instance_rect.zw, _29[uint(gl_VertexID) % 6u]);
    Varyings _out;
    _out.position = vec4((_42 * uniforms.toClip.xy) + uniforms.toClip.zw, 0.0, 1.0);
    _out.texel = _42;
    gl_Position = _out.position;
    kz_v0 = _out.texel;
}

