// The device tests' color on Direct3D 11 (color.frag's): each instance's, with red and blue swapped where the
// specialization constant (a macro here) says.
#ifndef KOMPOZ_CONSTANT_0
#define KOMPOZ_CONSTANT_0 int(0)
#endif

struct Varyings {
    float4 position : SV_Position;
    float4 color : COLOR;
    float2 uv : UV;
};

float4 main(Varyings v) : SV_Target {
    return KOMPOZ_CONSTANT_0 == 1 ? v.color.bgra : v.color;
}
