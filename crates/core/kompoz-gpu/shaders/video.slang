// Video (stage 17 V7): a decoder's frame made RGB on the GPU, and an HDR frame encoded for the
// display.
//
//   fs:      a frame's planes (YCbCr 4:2:0 in two planes, 4:2:0, 4:2:2, 4:4:0 or 4:4:4 in three, luma
//            alone, at 8..16 bits; or RGB) sampled
//            where the destination texel shows them (the visible part, turned and mirrored as
//            the stream says), chroma at its siting; the affine map `rowR/G/B` (matrix, range,
//            bit depth folded in by the renderer; RGB: its channels in order) gives R'G'B' — or, for
//            the matrices that aren't a matrix of R'G'B' (stage 18: BT.2020's constant luminance,
//            ICtCp, YCgCo-R), what `matrixStep` makes R'G'B' of (its rows diagonal, their other
//            entries the step's constants: kompoz-graphics' `MatrixStep`). SDR frames of BT.709's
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
    float4 chroma;   // the chroma samples' offset from luma's (0..1 of plane 0); planes (1 RGB, 2, 3) + 4 * the LUT's stage (0 none, 1 input, 2 display) + 16 * the matrix step (`matrixStep`); turns + 4 * mirrored + 8 * the LUT's size
    float4 tone;     // transfer (0 as it is, 1 SDR, 2 PQ, 3 HLG, 4 linear, 5..13 the other SDR curves: stepToLinear's 4..12); primaries (0 BT.709, 1 BT.2020, 2 P3, 3 BT.601 525, 4 625, 5 BT.470 M, 6 film, 7 XYZ, 8 DCI-P3, 9 EBU 3213); content peak, target peak (cd/m²)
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

// ARIB STD-B67's OETF: scene light (0..1) to an HLG value.
float sceneToHlg(float l) {
    const float a = 0.17883277;
    const float b = 0.28466892;
    const float c = 0.55991073;
    l = max(l, 0.0);
    return l <= 1.0 / 12.0 ? sqrt(3.0 * l) : min(a * log(12.0 * l - b) + c, 1.0);
}

// ---- Matrices that aren't a matrix of R'G'B' (stage 18) ---------------------------------------

// A transfer function (`curve`: 0 BT.709's OETF, 1 PQ normalised to 10000 cd/m², 2 HLG's OETF,
// 3 none; stage 18's other SDR curves, H.273's 4 gamma 2.2, 5 gamma 2.8, 6 SMPTE 240M's OETF,
// 7 and 8 the log curves of 100:1 and 316:1, 9 xvYCC's (BT.709's, sign-symmetric), 10 BT.1361's
// (BT.709's, a quarter of it at four times the value below zero), 11 sRGB's, 12 SMPTE ST 428's):
// a value to linear light, and back (BT.709's from zero: constant luminance's R and B below it, out
// of the gamut, clipped there).
float bt709ToLinear(float v) {
    v = max(v, 0.0);
    return v < 0.081 ? v / 4.5 : pow((v + 0.099) / 1.099, 1.0 / 0.45);
}

float bt709FromLinear(float l) {
    l = max(l, 0.0);
    return l < 0.018 ? l * 4.5 : 1.099 * pow(l, 0.45) - 0.099;
}

float stepToLinear(float v, int curve) {
    if (curve == 0) {
        return bt709ToLinear(v);
    } else if (curve == 1) {
        return pqToNits(v) / 10000.0;
    } else if (curve == 2) {
        return hlgToScene(v);
    } else if (curve == 4) {
        return pow(max(v, 0.0), 2.2);
    } else if (curve == 5) {
        return pow(max(v, 0.0), 2.8);
    } else if (curve == 6) {
        return v < 0.0913 ? v / 4.0 : pow((v + 0.1115) / 1.1115, 1.0 / 0.45);
    } else if (curve == 7) {
        return pow(10.0, 2.0 * (max(v, 0.0) - 1.0));
    } else if (curve == 8) {
        return pow(10.0, 2.5 * (max(v, 0.0) - 1.0));
    } else if (curve == 9) {
        return v < 0.0 ? -bt709ToLinear(-v) : bt709ToLinear(v);
    } else if (curve == 10) {
        return v < 0.0 ? -bt709ToLinear(-4.0 * v) / 4.0 : bt709ToLinear(v);
    } else if (curve == 11) {
        return srgbDecode(v);
    } else if (curve == 12) {
        return 52.37 / 48.0 * pow(max(v, 0.0), 2.6);
    }
    return v;
}

float stepFromLinear(float l, int curve) {
    if (curve == 0) {
        return bt709FromLinear(l);
    } else if (curve == 1) {
        return nitsToPq(l * 10000.0);
    } else if (curve == 2) {
        return sceneToHlg(l);
    } else if (curve == 4) {
        return pow(max(l, 0.0), 1.0 / 2.2);
    } else if (curve == 5) {
        return pow(max(l, 0.0), 1.0 / 2.8);
    } else if (curve == 6) {
        return l < 0.0228 ? l * 4.0 : 1.1115 * pow(l, 0.45) - 0.1115;
    } else if (curve == 7) {
        return max(1.0 + log10(max(l, 0.01)) / 2.0, 0.0);
    } else if (curve == 8) {
        return max(1.0 + log10(max(l, 0.0031622777)) / 2.5, 0.0);
    } else if (curve == 9) {
        return l < 0.0 ? -bt709FromLinear(-l) : bt709FromLinear(l);
    } else if (curve == 10) {
        return l < 0.0 ? -bt709FromLinear(-4.0 * l) / 4.0 : bt709FromLinear(l);
    } else if (curve == 11) {
        return srgbEncode(l);
    } else if (curve == 12) {
        return pow(max(l, 0.0) * 48.0 / 52.37, 1.0 / 2.6);
    }
    return l;
}

// (stage 18) The light an SDR value is shown as (1.0 SDR white), by `curve` (stepToLinear's
// numbers): BT.1886's display for BT.709's and SMPTE 240M's, and for xvYCC's and BT.1361's within
// 0..1 (outside it, their extended gamut: the OETF's inverse); the others' own (clipped to 0..1).
float sdrLight(float v, int curve) {
    bool extended = curve == 9 || curve == 10;
    if (curve == 0 || curve == 6 || (extended && v >= 0.0 && v <= 1.0)) {
        return pow(clamp(v, 0.0, 1.0), 2.4);
    }
    return stepToLinear(extended ? v : clamp(v, 0.0, 1.0), curve);
}

// R'G'B' from a sample through the rows and `step` (1..13 constant luminance through the curve
// step - 1; 14, 15 ICtCp's PQ and HLG forms; 16 YCgCo-R's lifting). The rows are diagonal: each
// component scaled and offset; their other entries the step's constants (constant luminance:
// rowR.yz Kr, Kb; rowG.xz Nb, Pb; rowB.xy Nr, Pr — the colour differences' scales below and above
// zero; YCgCo-R: rowR.y RGB's largest code).
float3 matrixStep(float3 ycbcr, int step) {
    float3 n = float3(uniforms.rowR.x * ycbcr.x + uniforms.rowR.w,
                      uniforms.rowG.y * ycbcr.y + uniforms.rowG.w,
                      uniforms.rowB.z * ycbcr.z + uniforms.rowB.w);
    if (step <= 13) {
        // BT.2020's constant luminance (H.273's equations 59 to 68): R' and B' from Y' and their
        // differences, G from the linear luminance, R and B.
        int curve = step - 1;
        float kr = uniforms.rowR.y;
        float kb = uniforms.rowR.z;
        float b = n.x + n.y * 2.0 * (n.y < 0 ? uniforms.rowG.x : uniforms.rowG.z);
        float r = n.x + n.z * 2.0 * (n.z < 0 ? uniforms.rowB.x : uniforms.rowB.y);
        float yl = stepToLinear(n.x, curve);
        float g = (yl - kr * stepToLinear(r, curve) - kb * stepToLinear(b, curve)) / (1.0 - kr - kb);
        return float3(r, stepFromLinear(g, curve), b);
    } else if (step <= 15) {
        // BT.2100's ICtCp: L'M'S', linear LMS, linear BT.2020 RGB, encoded again.
        bool hlg = step == 15;
        int curve = hlg ? 2 : 1;
        float3 lmsE = hlg
            ? float3(dot(float3(1.0, 0.01571858, 0.209581068), n),
                     dot(float3(1.0, -0.01571858, -0.209581068), n),
                     dot(float3(1.0, 1.02127108, -0.605274491), n))
            : float3(dot(float3(1.0, 0.008609037, 0.111029625), n),
                     dot(float3(1.0, -0.008609037, -0.111029625), n),
                     dot(float3(1.0, 0.560031336, -0.320627175), n));
        float3 lms = float3(stepToLinear(lmsE.x, curve), stepToLinear(lmsE.y, curve), stepToLinear(lmsE.z, curve));
        float3 rgb = float3(dot(float3(3.436606694, -2.506452119, 0.069845424), lms),
                            dot(float3(-0.791329556, 1.983600452, -0.192270896), lms),
                            dot(float3(-0.0259499, -0.098913715, 1.124863614), lms));
        return float3(stepFromLinear(rgb.r, curve), stepFromLinear(rgb.g, curve), stepFromLinear(rgb.b, curve));
    }
    // YCgCo-R (H.273's equations 62 to 65) on the rounded codes.
    float maxCode = uniforms.rowR.y;
    float3 c = round(n);
    float t = c.x - floor(c.y * 0.5);
    float g = t + c.y;
    float b = t - floor(c.z * 0.5);
    float r = b + c.z;
    return clamp(float3(r, g, b), 0.0, maxCode) / maxCode;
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
    } else if (primaries == 5) {
        // (stage 18) BT.470 System M's, film's, XYZ's, DCI-P3's, EBU 3213's: their whites adapted to
        // D65 by Bradford's.
        return float3(dot(float3(1.4861568, -0.4035549, -0.08260194), c),
                      dot(float3(-0.025101109, 0.9540247, 0.071076423), c),
                      dot(float3(-0.027224002, -0.044095233, 1.0713192), c));
    } else if (primaries == 6) {
        return float3(dot(float3(1.3461759, -0.33919507, -0.0069808445), c),
                      dot(float3(-0.04735102, 1.0660515, -0.018700511), c),
                      dot(float3(-0.021664982, -0.061313102, 1.0829781), c));
    } else if (primaries == 7) {
        return float3(dot(float3(3.1466577, -1.6664638, -0.4801939), c),
                      dot(float3(-0.9955216, 1.9557567, 0.039764872), c),
                      dot(float3(0.063594803, -0.21456322, 1.1509684), c));
    } else if (primaries == 8) {
        return float3(dot(float3(1.1575164, -0.15496238, -0.0025540281), c),
                      dot(float3(-0.041500072, 1.0455679, -0.0040678515), c),
                      dot(float3(-0.018050039, -0.078578273, 1.0966283), c));
    } else if (primaries == 9) {
        return float3(dot(float3(1.0252525, -0.026547534, 0.0012950751), c),
                      dot(float3(0.019393507, 0.948028, 0.032578484), c),
                      dot(float3(-0.0017695316, -0.0014423226, 1.0032119), c));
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

// Texel `at` of a plane, as it is (see primitives.slang's tableLoad: Slang's combined sampler's Load written out for
// WGSL and Metal).
float4 planeLoad(Sampler2D plane, int2 at) {
    __target_switch {
    case wgsl: __intrinsic_asm "textureLoad($0, $2, 0)";
    case metal: __intrinsic_asm "$0.read(uint2($2))";
    default: return plane.Load(int3(at, 0));
    }
}

// A chroma plane at `uv` (0..1), bilinearly between its texels' middles and clamped to its edges — what the sampler
// does — with the weights and the sums in f32: the four texels fetched. (A GPU's filtering isn't as exact everywhere:
// Apple's interpolates 16-bit planes short of their precision — a 10-bit code off by a fraction, which the matrix
// spreads to a code of R'G'B' — and most filter 8-bit ones to 8 bits. This is the CPU's model's, cpu.rs's
// `Plane::sample`, on every GPU.)
float4 chromaSample(Sampler2D plane, float2 uv) {
    uint w, h;
    plane.GetDimensions(w, h);
    float2 last = float2(float(w) - 1.0, float(h) - 1.0);
    float2 p = clamp(uv * float2(float(w), float(h)) - 0.5, float2(0.0, 0.0), last);
    float2 f0 = floor(p);
    int2 i0 = int2(f0);
    int2 i1 = int2(min(f0 + 1.0, last));
    float2 f = p - f0;
    float4 a = planeLoad(plane, i0);
    float4 b = planeLoad(plane, int2(i1.x, i0.y));
    float4 c = planeLoad(plane, int2(i0.x, i1.y));
    float4 d = planeLoad(plane, i1);
    float4 top = a + (b - a) * f.x;
    float4 bottom = c + (d - c) * f.x;
    return top + (bottom - top) * f.y;
}

[shader("fragment")]
float4 fs(Varyings v) : SV_Target {
    int planesAndStage = int(uniforms.chroma.z + 0.5);
    int planes = planesAndStage & 3;
    int lutStage = (planesAndStage >> 2) & 3;
    int step = planesAndStage >> 4;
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
            ycbcr.yz = chromaSample(plane1, cuv).rg;
        } else {
            ycbcr.y = chromaSample(plane1, cuv).r;
            ycbcr.z = chromaSample(plane2, cuv).r;
        }
    }
    float3 rgb;
    if (step == 0) {
        rgb = float3(dot(uniforms.rowR.xyz, ycbcr) + uniforms.rowR.w,
                     dot(uniforms.rowG.xyz, ycbcr) + uniforms.rowG.w,
                     dot(uniforms.rowB.xyz, ycbcr) + uniforms.rowB.w);
    } else {
        // (A sampler YCbCr conversion's one texture gives (Cr, Y, Cb): in Y, Cb, Cr's order for the
        // step's diagonal rows.)
        rgb = matrixStep(planes == 1 ? ycbcr.gbr : ycbcr, step);
    }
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
    // (transfer 1 SDR — BT.1886's —, 5 and on stage 18's other SDR curves: stepToLinear's 4 and on)
    bool sdr = transfer == 1 || transfer >= 5;
    if (sdr) {
        int curve = transfer == 1 ? 0 : transfer - 1;
        light = float3(sdrLight(rgb.r, curve), sdrLight(rgb.g, curve), sdrLight(rgb.b, curve));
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

    if (sdr) {
        // (SDR in other primaries, or of another curve, clipped to the gamut: BT.1886's family back
        // with its own gamma — its R'G'B' shown as they are, as every player shows them —, the
        // others with sRGB's curve, the window's.)
        float3 c = clamp(light, 0.0, 1.0);
        int curve = transfer == 1 ? 0 : transfer - 1;
        if (curve == 0 || curve == 6 || curve == 9 || curve == 10) {
            c = pow(c, 1.0 / 2.4);
        } else {
            c = float3(srgbEncode(c.r), srgbEncode(c.g), srgbEncode(c.b));
        }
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
