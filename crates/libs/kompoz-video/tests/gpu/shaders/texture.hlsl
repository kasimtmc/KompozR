// The device tests' texture on Direct3D 11 (texture.frag's): slot 0's texel at the texture coordinates, times the
// instance's alpha.
Texture2D source : register(t0);
SamplerState sourceSampler : register(s0);

struct Varyings {
    float4 position : SV_Position;
    float4 color : COLOR;
    float2 uv : UV;
};

float4 main(Varyings v) : SV_Target {
    return source.Sample(sourceSampler, v.uv) * v.color.a;
}
