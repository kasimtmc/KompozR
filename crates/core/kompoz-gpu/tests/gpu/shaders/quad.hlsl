// The device tests' vertex shader on Direct3D 11 (quad.vert's): each instance a rectangle (left, top, right, bottom
// in px) and a color (premultiplied), drawn as two triangles made from the vertex index; the texture coordinates go
// over the source rectangle in the uniforms. Compiled at run time, as the backend compiles every shader.
cbuffer Uniforms : register(b0) {
    float4 toClip;  // px to clip space: x * toClip.xy + toClip.zw
    float4 source;  // the texture coordinates at the rectangle's corners: left, top, right, bottom
};

struct Varyings {
    float4 position : SV_Position;
    float4 color : COLOR;
    float2 uv : UV;
};

Varyings main(float4 rect : KZ0, float4 color : KZ1, uint vertex : SV_VertexID) {
    static const float2 corners[6] = { float2(0, 0), float2(1, 0), float2(0, 1), float2(1, 0), float2(1, 1), float2(0, 1) };
    float2 corner = corners[vertex];
    float2 p = lerp(rect.xy, rect.zw, corner);
    Varyings v;
    v.position = float4(p * toClip.xy + toClip.zw, 0, 1);
    v.color = color;
    v.uv = lerp(source.xy, source.zw, corner);
    return v;
}
