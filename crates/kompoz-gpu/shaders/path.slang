// The path renderer's coverage: each edge of a path's polygons adds, to every pixel of the mask
// to its right, the part of the pixel it covers, signed by the way it goes (down: +1). Summed by
// additive blending into a 16-bit float mask, that is the winding number at the pixel's middle
// where nothing crosses it, and its exact area coverage where an edge does: shaders/primitives.slang
// turns it into coverage by the non-zero or even-odd rule. The same arithmetic as FreeType's
// rasterizer, done per pixel. Not anti-aliased (mode.x): each edge adds its sign to the pixels
// whose middle lies right of it on a row it crosses (from just below its top to its bottom, as
// Skia's scan converter rounds an edge's ends), so the sum is the winding number at the middle.
//
// Positions are pixels of the mask, y down; an edge is in its own pixels (see vs).

#ifdef KOMPOZ_SPIRV
#define VERTEX_ID SV_VulkanVertexID
#else
#define VERTEX_ID SV_VertexID
#endif

struct Uniforms {
    float4 toClip;  // clip = position * toClip.xy + toClip.zw
};
[[vk::push_constant]] ConstantBuffer<Uniforms> uniforms;

struct Instance {
    float4 edge : EDGE;      // x0, y0, x1, y1
    float4 region : REGION;  // the path's part of the mask: x0, y0, x1, y1
    float4 mode : MODE;      // x: not anti-aliased; yz: the mask's pixels less the edge's (whole ones)
};

struct Varyings {
    float4 position : SV_Position;
    nointerpolation float4 edge : EDGE;
    nointerpolation float aliased : ALIASED;
    nointerpolation float2 offset : OFFSET;
};

[shader("vertex")]
Varyings vs(Instance instance, uint vertex : VERTEX_ID) {
    static const float2 corners[6] = { float2(0, 0), float2(1, 0), float2(1, 1), float2(0, 0), float2(1, 1), float2(0, 1) };
    float2 corner = corners[vertex % 6];
    // (The edge in its own pixels — the drawing's —, its part of the mask `offset` from there: its coverage worked
    // out where it is, the same numbers wherever its part of the mask is, a bitmap's tile's or one texture's.)
    float2 offset = instance.mode.yz;
    float4 e = instance.edge, r = instance.region;
    // From the pixel the edge starts in to the region's right side, the rows it spans.
    float4 quad = float4(floor(min(e.x, e.z)) + offset.x, floor(min(e.y, e.w)) + offset.y, r.z, ceil(max(e.y, e.w)) + offset.y);
    quad = float4(max(quad.xy, r.xy), min(quad.zw, r.zw));
    quad.zw = max(quad.zw, quad.xy);
    float2 p = lerp(quad.xy, quad.zw, corner);
    Varyings out;
    out.position = float4(p * uniforms.toClip.xy + uniforms.toClip.zw, 0, 1);
    out.edge = e;
    out.offset = offset;
    out.aliased = instance.mode.x;
    return out;
}

// The integral of clamp(1 - t, 0, 1) from minus infinity, up to t.
float rampIntegral(float t) {
    return t <= 0 ? t : (t < 1 ? t - 0.5 * t * t : 0.5);
}

[shader("fragment")]
float4 fs(Varyings v) : SV_Target {
    float2 cell = floor(v.position.xy) - v.offset;
    float4 e = v.edge;
    float sign = e.w > e.y ? 1 : -1;
    if (v.aliased > 0.5) {
        float2 middle = cell + 0.5;
        float lo = min(e.y, e.w), hi = max(e.y, e.w);
        float crossing = 0;
        if (lo < middle.y && middle.y <= hi) {
            float2 from = abs(e.w - middle.y) < abs(e.y - middle.y) ? e.zw : e.xy;
            float x = from.x + (middle.y - from.y) * (e.z - e.x) / (e.w - e.y);
            crossing = x < middle.x ? sign : 0;
        }
        return float4(crossing, 0, 0, 0);
    }
    // The edge within the pixel's row.
    float top = max(min(e.y, e.w), cell.y), bottom = min(max(e.y, e.w), cell.y + 1);
    float height = bottom - top;
    if (height <= 0) return float4(0, 0, 0, 0);
    float dxdy = (e.z - e.x) / (e.w - e.y);
    // From the end nearer the row (the same whichever way the edge goes: one cut where it passes
    // behind the eye can be very far away).
    float2 from = abs(e.w - top) < abs(e.y - top) ? e.zw : e.xy;
    // Where it is at the row's part's top and bottom, from the pixel's left side (the pixel taken off first: the
    // difference of two near numbers is exact, what is added to it small).
    float near = from.x - cell.x;
    float xa = near + (top - from.y) * dxdy, xb = near + (bottom - from.y) * dxdy;
    float lo = min(xa, xb), hi = max(xa, xb);
    // How much of the row's part of the pixel lies right of the edge: the average of
    // clamp(1 - x, 0, 1) along it. All of it where the edge is left of the pixel, none where it is
    // right of it, without a division: the integral's difference over the edge's width is (x - x)
    // over (x - x) there, which a driver may work out two ways (Vulkan lets it rearrange what isn't
    // `precise`): for a nearly upright edge, a width of 1e-5 px against xa's rounding tens of pixels
    // on, far from 1 — a row of a filled shape left darker right of its nearly upright side (what
    // MaterialShapes.Sunny's row through its tips showed on an Adreno 750, from the middle on). Nearly
    // upright across the pixel: the ramp at the middle (exact where both ends are in the pixel).
    float covered;
    if (hi <= 0) {
        covered = 1;
    } else if (lo >= 1) {
        covered = 0;
    } else if (hi - lo < 1.0 / 256) {
        covered = saturate(1 - 0.5 * (xa + xb));
    } else {
        covered = (rampIntegral(hi) - rampIntegral(lo)) / (hi - lo);
    }
    return float4(sign * height * covered, 0, 0, 0);
}
