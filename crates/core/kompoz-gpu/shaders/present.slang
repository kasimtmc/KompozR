// The window's frame presented (stage 17 V7; its own shader since stage 20, when video's conversion moved to the
// kompoz-video library): a frame drawn for an HDR display (half floats, extended sRGB-encoded, 1.0 SDR white)
// encoded for its swapchain — scRGB (linear, 1.0 = 80 cd/m²), linear with 1.0 SDR white (Apple's EDR, Android's
// extended sRGB), HDR10 (BT.2020's primaries, PQ of cd/m²), or as it is (the web's extended sRGB canvas) —, or for
// an SDR display of a wide gamut (Display P3, sRGB's curve, what is past it clipped).
//
// Positions are texels of the destination, y down; `q` is where in the destination (0..1).

#ifdef KOMPOZ_SPIRV
#define VERTEX_ID SV_VulkanVertexID
#else
#define VERTEX_ID SV_VertexID
#endif

struct Uniforms {
    float4 toClip;   // clip = position * toClip.xy + toClip.zw
    float4 map;      // the part of the frame shown: x, y, width, height (0..1)
    float4 encode;   // the encoding (0 scRGB, 1 linear with 1.0 SDR white, 2 HDR10's PQ, 3 as it is, 4 Display P3); SDR white (cd/m²); the quarter turns (clockwise)
};
[[vk::push_constant]] ConstantBuffer<Uniforms> uniforms;

[[vk::binding(1, 0)]] Sampler2D frame;

struct Instance {
    float4 rect : RECT;  // what it draws: x0, y0, x1, y1
};

struct Varyings {
    float4 position : SV_Position;
    float2 q : TEXEL;  // where in the destination, 0..1
};

[shader("vertex")]
Varyings vs(Instance instance, uint vertex : VERTEX_ID) {
    static const float2 corners[6] = { float2(0, 0), float2(1, 0), float2(1, 1), float2(0, 0), float2(1, 1), float2(0, 1) };
    float2 c = corners[vertex % 6];
    float2 p = lerp(instance.rect.xy, instance.rect.zw, c);
    Varyings out;
    out.position = float4(p * uniforms.toClip.xy + uniforms.toClip.zw, 0, 1);
    out.q = c;
    return out;
}

// Where in the upright frame (0..1) a point q of a destination turned clockwise by `turns` quarter turns shows.
float2 unturn(float2 q, int turns) {
    float2 s = q;
    if (turns == 1) {
        s = float2(q.y, 1 - q.x);
    } else if (turns == 2) {
        s = float2(1 - q.x, 1 - q.y);
    } else if (turns == 3) {
        s = float2(1 - q.y, q.x);
    }
    return s;
}

static const float PQ_M1 = 2610.0 / 16384.0;
static const float PQ_M2 = 2523.0 / 4096.0 * 128.0;
static const float PQ_C1 = 3424.0 / 4096.0;
static const float PQ_C2 = 2413.0 / 4096.0 * 32.0;
static const float PQ_C3 = 2392.0 / 4096.0 * 32.0;

// cd/m² to a PQ value (SMPTE ST 2084).
float nitsToPq(float nits) {
    float y = pow(clamp(nits / 10000.0, 0.0, 1.0), PQ_M1);
    return pow((PQ_C1 + PQ_C2 * y) / (1.0 + PQ_C3 * y), PQ_M2);
}

// sRGB's curve, extended past 0..1 with its sign kept (what the frame's values are blended in).
float srgbEncode(float v) {
    float a = abs(v);
    float e = a <= 0.0031308 ? a * 12.92 : 1.055 * pow(a, 1.0 / 2.4) - 0.055;
    return v < 0 ? -e : e;
}

float srgbDecode(float e) {
    float a = abs(e);
    float v = a <= 0.04045 ? a / 12.92 : pow((a + 0.055) / 1.055, 2.4);
    return e < 0 ? -v : v;
}

[shader("fragment")]
float4 fs(Varyings v) : SV_Target {
    float2 s = unturn(v.q, int(uniforms.encode.z) & 3);
    float2 uv = uniforms.map.xy + s * uniforms.map.zw;
    float4 t = frame.SampleLevel(uv, 0);
    int encoding = int(uniforms.encode.x);
    if (encoding == 3) {
        return t;
    }
    if (encoding == 4) {
        // (Its color without its alpha: a transparent window's translucent colors the same as in sRGB.)
        float a = t.a > 0 ? t.a : 1.0;
        float3 c = t.rgb / a;
        float3 l = float3(srgbDecode(c.r), srgbDecode(c.g), srgbDecode(c.b));
        float3 p3 = saturate(float3(dot(float3(0.822462, 0.177538, 0.0), l),
                                    dot(float3(0.0331942, 0.9668058, 0.0), l),
                                    dot(float3(0.0170826, 0.0723974, 0.91052), l)));
        return float4(float3(srgbEncode(p3.r), srgbEncode(p3.g), srgbEncode(p3.b)) * a, t.a);
    }
    float3 light = float3(srgbDecode(t.r), srgbDecode(t.g), srgbDecode(t.b));
    float white = uniforms.encode.y;
    if (encoding == 0) {
        return float4(light * (white / 80.0), t.a);
    } else if (encoding == 1) {
        return float4(light, t.a);
    }
    float3 bt2020 = float3(dot(float3(0.6274039, 0.329283, 0.0433131), light),
                           dot(float3(0.0690973, 0.9195404, 0.0113623), light),
                           dot(float3(0.0163914, 0.0880133, 0.8955953), light));
    float3 nits = max(bt2020, 0.0) * white;
    return float4(nitsToPq(nits.r), nitsToPq(nits.g), nitsToPq(nits.b), t.a);
}
