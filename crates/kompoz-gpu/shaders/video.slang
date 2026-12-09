// Video (stage 17 V7): a decoder's frame made RGB on the GPU, and an HDR frame encoded for the
// display.
//
//   fs:      a frame's planes (YCbCr 4:2:0 in two planes, 4:2:0, 4:2:2, 4:4:0 or 4:4:4 in three, luma
//            alone, at 8..16 bits; or RGB) sampled
//            where the destination texel shows them (the visible part, turned and mirrored as
//            the stream says), chroma at its siting; the affine map `rowR/G/B` (matrix, range,
//            bit depth folded in by the renderer; RGB: its channels in order) gives R'G'B'. SDR frames of BT.709's
//            primaries go out as they are (as a decoder's RGB would: nothing changes for them).
//            Others are made light (BT.1886's 2.4 gamma for SDR, PQ, HLG with its OOTF, or
//            linear), relative to SDR white (1.0), their primaries made BT.709's, tone mapped
//            (BT.2390's EETF in PQ, on the largest component, the others scaled with it) to the
//            target's peak when they go past it, and encoded: SDR content with BT.1886's gamma
//            again, HDR with sRGB's curve extended past 1 (sign kept) — what the frame's other
//            content is blended in. An SDR target clamps to 0..1; an HDR one (a half-float
//            texture) keeps values above 1: above SDR white.
//            (stage 17 V8) A LUT (a colour transform's: log footage made viewable, a .cube file) is
//            applied either to the R'G'B' code values first (input stage: the transfer and primaries
//            the renderer gives are then its output's) or to what the frame shows at the end (display
//            stage; an HDR target's values brought into 0..1 by its headroom around it). The table is
//            an atlas of its blue slices side by side (N² × N texels), sampled trilinearly.
//   present: a frame drawn for an HDR display (half floats, extended sRGB-encoded, 1.0 SDR
//            white) encoded for its swapchain: scRGB (linear, 1.0 = 80 cd/m²), linear with 1.0
//            SDR white (Apple's EDR, Android's extended sRGB), HDR10 (BT.2020's primaries, PQ of
//            cd/m²), or as it is (the web's extended sRGB canvas); or for an SDR display of a
//            wide gamut (Display P3, sRGB's curve, what is past it clipped).
//
// Positions are texels of the destination, y down; `q` is where in the destination (0..1).

#ifdef KOMPOZ_SPIRV
#define VERTEX_ID SV_VulkanVertexID
#else
#define VERTEX_ID SV_VertexID
#endif

struct Uniforms {
    float4 toClip;   // clip = position * toClip.xy + toClip.zw
    float4 map;      // the visible part in the planes' coordinates: x, y, width, height (0..1 of plane 0)
    float4 rowR;     // R' = dot(rowR.xyz, ycbcr) + rowR.w
    float4 rowG;
    float4 rowB;
    float4 chroma;   // the chroma samples' offset from luma's (0..1 of plane 0); planes (1 RGB, 2, 3) + 4 * the LUT's stage (0 none, 1 input, 2 display); turns + 4 * mirrored + 8 * the LUT's size
    float4 tone;     // transfer (0 as it is, 1 SDR, 2 PQ, 3 HLG, 4 linear); primaries (0 BT.709, 1 BT.2020, 2 P3, 3 BT.601 525, 4 625); content peak, target peak (cd/m²)
    float4 extra;    // SDR white (cd/m²); the target is HDR (1) or SDR (0); HLG's nominal peak (cd/m²); a linear frame's scale to 1.0 = SDR white
};
[[vk::push_constant]] ConstantBuffer<Uniforms> uniforms;

[[vk::binding(1, 0)]] Sampler2D plane0;  // luma, or RGB(A)
[[vk::binding(2, 0)]] Sampler2D plane1;  // CbCr (two planes), or Cb
[[vk::binding(3, 0)]] Sampler2D plane2;  // Cr (three planes)
[[vk::binding(4, 0)]] Sampler2D lut;     // a colour transform's 3D LUT as an atlas of N blue slices (N² × N)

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

// Where in the upright source (0..1) a point q of a destination turned clockwise by `turns`
// quarter turns shows, mirrored left to right (before turning) if `mirrored`.
float2 unturn(float2 q, int turns, bool mirrored) {
    float2 s = q;
    if (turns == 1) {
        s = float2(q.y, 1 - q.x);
    } else if (turns == 2) {
        s = float2(1 - q.x, 1 - q.y);
    } else if (turns == 3) {
        s = float2(1 - q.y, q.x);
    }
    if (mirrored) {
        s.x = 1 - s.x;
    }
    return s;
}

// ---- Transfer functions -----------------------------------------------------------------------

static const float PQ_M1 = 2610.0 / 16384.0;
static const float PQ_M2 = 2523.0 / 4096.0 * 128.0;
static const float PQ_C1 = 3424.0 / 4096.0;
static const float PQ_C2 = 2413.0 / 4096.0 * 32.0;
static const float PQ_C3 = 2392.0 / 4096.0 * 32.0;

// SMPTE ST 2084: a PQ value to cd/m².
float pqToNits(float e) {
    float p = pow(clamp(e, 0.0, 1.0), 1.0 / PQ_M2);
    return 10000.0 * pow(max(p - PQ_C1, 0.0) / (PQ_C2 - PQ_C3 * p), 1.0 / PQ_M1);
}

// cd/m² to a PQ value.
float nitsToPq(float nits) {
    float y = pow(clamp(nits / 10000.0, 0.0, 1.0), PQ_M1);
    return pow((PQ_C1 + PQ_C2 * y) / (1.0 + PQ_C3 * y), PQ_M2);
}

// ARIB STD-B67's inverse OETF: an HLG value to scene light (0..1).
float hlgToScene(float e) {
    const float a = 0.17883277;
    const float b = 0.28466892;
    const float c = 0.55991073;
    e = max(e, 0.0);
    return e <= 0.5 ? e * e / 3.0 : (exp((e - c) / a) + b) / 12.0;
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

float3 primariesTo709(float3 c, int primaries) {
    if (primaries == 1) {
        return float3(dot(float3(1.660491, -0.5876411, -0.0728499), c),
                      dot(float3(-0.1245505, 1.1328999, -0.0083494), c),
                      dot(float3(-0.0181508, -0.1005789, 1.1187297), c));
    } else if (primaries == 2) {
        return float3(dot(float3(1.2249402, -0.2249402, 0.0), c),
                      dot(float3(-0.042057, 1.042057, 0.0), c),
                      dot(float3(-0.0196376, -0.078636, 1.0982736), c));
    } else if (primaries == 3) {
        return float3(dot(float3(0.9395421, 0.0501814, 0.0102766), c),
                      dot(float3(0.0177722, 0.9657929, 0.0164349), c),
                      dot(float3(-0.0016216, -0.0043697, 1.0059913), c));
    } else if (primaries == 4) {
        return float3(dot(float3(1.0440432, -0.0440432, 0.0), c),
                      c.y,
                      dot(float3(0.0, 0.0117934, 0.9882066), c));
    }
    return c;
}

// ITU-R BT.2390's EETF: cd/m² of content peaking at `peak` brought under `target` (a knee, then
// a Hermite spline to the target's peak, in PQ).
float eetf(float nits, float peak, float target) {
    if (peak <= target) {
        return min(nits, target);
    }
    float pqPeak = nitsToPq(peak);
    float e1 = nitsToPq(nits) / pqPeak;
    float maxLum = nitsToPq(target) / pqPeak;
    float ks = 1.5 * maxLum - 0.5;
    float e2 = e1;
    if (e1 > ks) {
        float t = (e1 - ks) / (1.0 - ks);
        float t2 = t * t;
        float t3 = t2 * t;
        e2 = (2 * t3 - 3 * t2 + 1) * ks + (t3 - 2 * t2 + t) * (1.0 - ks) + (-2 * t3 + 3 * t2) * maxLum;
    }
    return pqToNits(min(e2, 1.0) * pqPeak);
}

// The LUT (`n`³) at `c` (0..1): bilinear in red and green inside a blue slice, between two slices.
float3 lutSample(float3 c, float n) {
    float3 p = clamp(c, 0.0, 1.0) * (n - 1.0);
    float b0 = floor(p.b);
    float b1 = min(b0 + 1.0, n - 1.0);
    float2 rg = float2(p.r + 0.5, p.g + 0.5);
    float3 lo = lut.SampleLevel(float2((rg.x + b0 * n) / (n * n), rg.y / n), 0).rgb;
    float3 hi = lut.SampleLevel(float2((rg.x + b1 * n) / (n * n), rg.y / n), 0).rgb;
    return lerp(lo, hi, p.b - b0);
}

// The display stage's LUT on encoded values (an HDR target's brought under 1 by `headroom` around it).
float3 displayLut(float3 encoded, float n, float headroom) {
    if (headroom <= 1.0) {
        return lutSample(encoded, n);
    }
    float3 light = float3(srgbDecode(encoded.r), srgbDecode(encoded.g), srgbDecode(encoded.b)) / headroom;
    float3 e = lutSample(float3(srgbEncode(light.r), srgbEncode(light.g), srgbEncode(light.b)), n);
    light = float3(srgbDecode(e.r), srgbDecode(e.g), srgbDecode(e.b)) * headroom;
    return float3(srgbEncode(light.r), srgbEncode(light.g), srgbEncode(light.b));
}

[shader("fragment")]
float4 fs(Varyings v) : SV_Target {
    int planesAndStage = int(uniforms.chroma.z + 0.5);
    int planes = planesAndStage & 3;
    int lutStage = planesAndStage >> 2;
    int orientationAndSize = int(uniforms.chroma.w + 0.5);
    int orientation = orientationAndSize & 7;
    float lutSize = float(orientationAndSize >> 3);
    float2 s = unturn(v.q, orientation & 3, (orientation & 4) != 0);
    float2 uv = uniforms.map.xy + s * uniforms.map.zw;

    // (RGB: its channels through the rows too — which pick them in the frame's order.)
    float3 ycbcr;
    float alpha = 1.0;
    if (planes == 1) {
        float4 t = plane0.SampleLevel(uv, 0);
        ycbcr = t.rgb;
        alpha = t.a;
    } else {
        // (Chroma's coordinates from luma's: the planes' sizes say how it is subsampled — 4:2:0, 4:2:2, 4:4:0,
        // 4:4:4; a subsampled odd size's last chroma texel half past luma's edge —, chroma.xy its siting's offset.)
        uint w0, h0, w1, h1;
        plane0.GetDimensions(w0, h0);
        plane1.GetDimensions(w1, h1);
        float2 lumaSize = float2(float(w0), float(h0));
        float2 chromaSize = float2(float(w1), float(h1));
        float2 factor = max(floor(lumaSize / chromaSize + 0.5), float2(1.0, 1.0));
        float2 cuv = (uv + uniforms.chroma.xy) * lumaSize / (factor * chromaSize);
        ycbcr.x = plane0.SampleLevel(uv, 0).r;
        if (planes == 2) {
            ycbcr.yz = plane1.SampleLevel(cuv, 0).rg;
        } else {
            ycbcr.y = plane1.SampleLevel(cuv, 0).r;
            ycbcr.z = plane2.SampleLevel(cuv, 0).r;
        }
    }
    float3 rgb = float3(dot(uniforms.rowR.xyz, ycbcr) + uniforms.rowR.w,
                        dot(uniforms.rowG.xyz, ycbcr) + uniforms.rowG.w,
                        dot(uniforms.rowB.xyz, ycbcr) + uniforms.rowB.w);
    if (lutStage == 1) {
        rgb = lutSample(rgb, lutSize);
    }

    int transfer = int(uniforms.tone.x);
    bool hdrTarget = uniforms.extra.y > 0.5;
    float white = uniforms.extra.x;
    float headroom = hdrTarget ? uniforms.tone.w / white : 1.0;
    if (transfer == 0) {
        // (SDR in BT.709's primaries, or log footage: as it is, as a decoder's RGB is shown.)
        float3 c = clamp(rgb, 0.0, 1.0);
        if (lutStage == 2) {
            c = lutSample(c, lutSize);
        }
        return float4(c, alpha);
    }
    // Light, relative to SDR white.
    float3 light;
    if (transfer == 1) {
        float3 c = clamp(rgb, 0.0, 1.0);
        light = pow(c, 2.4);
    } else if (transfer == 2) {
        float3 c = clamp(rgb, 0.0, 1.0);
        light = float3(pqToNits(c.r), pqToNits(c.g), pqToNits(c.b)) / white;
    } else if (transfer == 3) {
        // HLG: scene light through the OOTF at its nominal peak Lw (gamma 1.2 at 1000 cd/m²,
        // BT.2100's extension elsewhere), on BT.2020's luminance.
        float lw = uniforms.extra.z;
        float3 c = clamp(rgb, 0.0, 1.0);
        float3 scene = float3(hlgToScene(c.r), hlgToScene(c.g), hlgToScene(c.b));
        float gamma = 1.2 + 0.42 * log10(lw / 1000.0);
        float ys = dot(float3(0.2627, 0.6780, 0.0593), scene);
        light = scene * (lw * pow(max(ys, 1e-6), gamma - 1.0)) / white;
    } else {
        light = rgb * uniforms.extra.w;
    }
    light = primariesTo709(light, int(uniforms.tone.y));

    if (transfer == 1) {
        // (SDR in other primaries: back with its own gamma, clipped to the gamut.)
        float3 c = pow(clamp(light, 0.0, 1.0), 1.0 / 2.4);
        if (lutStage == 2) {
            c = lutSample(c, lutSize);
        }
        return float4(c, alpha);
    }
    // Tone mapped to the target's peak (cd/m²) on the largest component.
    float peak = uniforms.tone.z;
    float target = uniforms.tone.w;
    float3 positive = max(light, 0.0);
    float m = max(positive.r, max(positive.g, positive.b)) * white;
    if (m > 0 && peak > target) {
        positive *= eetf(m, peak, target) / m;
    } else {
        positive = min(positive, target / white);
    }
    float3 encoded = float3(srgbEncode(positive.r), srgbEncode(positive.g), srgbEncode(positive.b));
    if (!hdrTarget) {
        encoded = clamp(encoded, 0.0, 1.0);
    }
    if (lutStage == 2) {
        encoded = displayLut(encoded, lutSize, headroom);
    }
    return float4(encoded, alpha);
}

// ---- Present ----------------------------------------------------------------------------------

[shader("fragment")]
float4 present(Varyings v) : SV_Target {
    // (The same uniforms: map = the frame's part; chroma.w the quarter turns; tone.x the
    // encoding: 0 scRGB, 1 linear (1.0 = SDR white), 2 HDR10 PQ, 3 as it is (extended sRGB), 4 Display P3;
    // extra.x SDR white.)
    int orientation = int(uniforms.chroma.w);
    float2 s = unturn(v.q, orientation & 3, false);
    float2 uv = uniforms.map.xy + s * uniforms.map.zw;
    float4 t = plane0.SampleLevel(uv, 0);  // (the frame)
    int encoding = int(uniforms.tone.x);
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
    float white = uniforms.extra.x;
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
