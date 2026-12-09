diagnostic(off, derivative_uniformity);
struct Uniforms_std430_0
{
    @align(16) toClip_0 : vec4<f32>,
    @align(16) map_0 : vec4<f32>,
    @align(16) rowR_0 : vec4<f32>,
    @align(16) rowG_0 : vec4<f32>,
    @align(16) rowB_0 : vec4<f32>,
    @align(16) chroma_0 : vec4<f32>,
    @align(16) tone_0 : vec4<f32>,
    @align(16) extra_0 : vec4<f32>,
};

@binding(0) @group(0) var<uniform> uniforms_0 : Uniforms_std430_0;
@binding(1) @group(0) var plane0_texture_0 : texture_2d<f32>;

@binding(2) @group(0) var plane0_sampler_0 : sampler;

@binding(3) @group(0) var plane1_texture_0 : texture_2d<f32>;

@binding(4) @group(0) var plane1_sampler_0 : sampler;

@binding(5) @group(0) var plane2_texture_0 : texture_2d<f32>;

@binding(6) @group(0) var plane2_sampler_0 : sampler;

@binding(7) @group(0) var lut_texture_0 : texture_2d<f32>;

@binding(8) @group(0) var lut_sampler_0 : sampler;

fn unturn_0( q_0 : vec2<f32>,  turns_0 : i32,  mirrored_0 : bool) -> vec2<f32>
{
    var s_0 : vec2<f32> = q_0;
    if(turns_0 == i32(1))
    {
        s_0 = vec2<f32>(q_0.y, 1.0f - q_0.x);
    }
    else
    {
        if(turns_0 == i32(2))
        {
            s_0 = vec2<f32>(1.0f - q_0.x, 1.0f - q_0.y);
        }
        else
        {
            if(turns_0 == i32(3))
            {
                s_0 = vec2<f32>(1.0f - q_0.y, q_0.x);
            }
        }
    }
    if(mirrored_0)
    {
        s_0[i32(0)] = 1.0f - s_0.x;
    }
    return s_0;
}

fn lutSample_0( c_0 : vec3<f32>,  n_0 : f32) -> vec3<f32>
{
    var _S1 : f32 = n_0 - 1.0f;
    var p_0 : vec3<f32> = clamp(c_0, vec3<f32>(0.0f), vec3<f32>(1.0f)) * vec3<f32>(_S1);
    var _S2 : f32 = p_0.z;
    var b0_0 : f32 = floor(_S2);
    var _S3 : f32 = p_0.x + 0.5f;
    var _S4 : f32 = p_0.y + 0.5f;
    var _S5 : f32 = n_0 * n_0;
    return mix((textureSampleLevel((lut_texture_0), (lut_sampler_0), (vec2<f32>((_S3 + b0_0 * n_0) / _S5, _S4 / n_0)), (0.0f))).xyz, (textureSampleLevel((lut_texture_0), (lut_sampler_0), (vec2<f32>((_S3 + min(b0_0 + 1.0f, _S1) * n_0) / _S5, _S4 / n_0)), (0.0f))).xyz, vec3<f32>((_S2 - b0_0)));
}

fn pqToNits_0( e_0 : f32) -> f32
{
    var p_1 : f32 = pow(clamp(e_0, 0.0f, 1.0f), 0.012683313339948654f);
    return 10000.0f * pow(max(p_1 - 0.8359375f, 0.0f) / (18.8515625f - 18.6875f * p_1), 6.2773947715759277f);
}

fn hlgToScene_0( e_1 : f32) -> f32
{
    var _S6 : f32 = max(e_1, 0.0f);
    var _S7 : f32;
    if((_S6 <= 0.5f))
    {
        _S7 = _S6 * _S6 / 3.0f;
    }
    else
    {
        _S7 = (exp((_S6 - 0.55991071462631226f) / 0.1788327693939209f) + 0.28466892242431641f) / 12.0f;
    }
    return _S7;
}

fn primariesTo709_0( c_1 : vec3<f32>,  primaries_0 : i32) -> vec3<f32>
{
    if(primaries_0 == i32(1))
    {
        return vec3<f32>(dot(vec3<f32>(1.6604909896850586f, -0.58764111995697021f, -0.072849899530410767f), c_1), dot(vec3<f32>(-0.12455049902200699f, 1.1328998804092407f, -0.0083494000136852264f), c_1), dot(vec3<f32>(-0.018150800839066505f, -0.10057889670133591f, 1.1187297105789185f), c_1));
    }
    else
    {
        if(primaries_0 == i32(2))
        {
            return vec3<f32>(dot(vec3<f32>(1.2249401807785034f, -0.22494019567966461f, 0.0f), c_1), dot(vec3<f32>(-0.04205700010061264f, 1.0420570373535156f, 0.0f), c_1), dot(vec3<f32>(-0.019637599587440491f, -0.078635998070240021f, 1.0982736349105835f), c_1));
        }
        else
        {
            if(primaries_0 == i32(3))
            {
                return vec3<f32>(dot(vec3<f32>(0.93954211473464966f, 0.050181400030851364f, 0.010276599787175655f), c_1), dot(vec3<f32>(0.017772199586033821f, 0.96579289436340332f, 0.016434900462627411f), c_1), dot(vec3<f32>(-0.0016216000076383352f, -0.0043696998618543148f, 1.0059913396835327f), c_1));
            }
            else
            {
                if(primaries_0 == i32(4))
                {
                    return vec3<f32>(dot(vec3<f32>(1.0440431833267212f, -0.044043198227882385f, 0.0f), c_1), c_1.y, dot(vec3<f32>(0.0f, 0.011793400160968304f, 0.98820662498474121f), c_1));
                }
            }
        }
    }
    return c_1;
}

fn nitsToPq_0( nits_0 : f32) -> f32
{
    var y_0 : f32 = pow(clamp(nits_0 / 10000.0f, 0.0f, 1.0f), 0.1593017578125f);
    return pow((0.8359375f + 18.8515625f * y_0) / (1.0f + 18.6875f * y_0), 78.84375f);
}

fn eetf_0( nits_1 : f32,  peak_0 : f32,  target_0 : f32) -> f32
{
    if((peak_0 <= target_0))
    {
        return min(nits_1, target_0);
    }
    var pqPeak_0 : f32 = nitsToPq_0(peak_0);
    var e1_0 : f32 = nitsToPq_0(nits_1) / pqPeak_0;
    var maxLum_0 : f32 = nitsToPq_0(target_0) / pqPeak_0;
    var ks_0 : f32 = 1.5f * maxLum_0 - 0.5f;
    var e2_0 : f32;
    if((e1_0 > ks_0))
    {
        var _S8 : f32 = 1.0f - ks_0;
        var t_0 : f32 = (e1_0 - ks_0) / _S8;
        var t2_0 : f32 = t_0 * t_0;
        var t3_0 : f32 = t2_0 * t_0;
        var _S9 : f32 = 3.0f * t2_0;
        e2_0 = (2.0f * t3_0 - _S9 + 1.0f) * ks_0 + (t3_0 - 2.0f * t2_0 + t_0) * _S8 + (-2.0f * t3_0 + _S9) * maxLum_0;
    }
    else
    {
        e2_0 = e1_0;
    }
    return pqToNits_0(min(e2_0, 1.0f) * pqPeak_0);
}

fn srgbEncode_0( v_0 : f32) -> f32
{
    var a_0 : f32 = abs(v_0);
    var e_2 : f32;
    if((a_0 <= 0.0031308000907301903f))
    {
        e_2 = a_0 * 12.920000076293945f;
    }
    else
    {
        e_2 = 1.0549999475479126f * pow(a_0, 0.4166666567325592f) - 0.054999999701976776f;
    }
    if((v_0 < 0.0f))
    {
        e_2 = - e_2;
    }
    return e_2;
}

fn srgbDecode_0( e_3 : f32) -> f32
{
    var a_1 : f32 = abs(e_3);
    var v_1 : f32;
    if((a_1 <= 0.040449999272823334f))
    {
        v_1 = a_1 / 12.920000076293945f;
    }
    else
    {
        v_1 = pow((a_1 + 0.054999999701976776f) / 1.0549999475479126f, 2.4000000953674316f);
    }
    if((e_3 < 0.0f))
    {
        v_1 = - v_1;
    }
    return v_1;
}

fn displayLut_0( encoded_0 : vec3<f32>,  n_1 : f32,  headroom_0 : f32) -> vec3<f32>
{
    if((headroom_0 <= 1.0f))
    {
        return lutSample_0(encoded_0, n_1);
    }
    var _S10 : vec3<f32> = vec3<f32>(headroom_0);
    var light_0 : vec3<f32> = vec3<f32>(srgbDecode_0(encoded_0.x), srgbDecode_0(encoded_0.y), srgbDecode_0(encoded_0.z)) / _S10;
    var e_4 : vec3<f32> = lutSample_0(vec3<f32>(srgbEncode_0(light_0.x), srgbEncode_0(light_0.y), srgbEncode_0(light_0.z)), n_1);
    var light_1 : vec3<f32> = vec3<f32>(srgbDecode_0(e_4.x), srgbDecode_0(e_4.y), srgbDecode_0(e_4.z)) * _S10;
    return vec3<f32>(srgbEncode_0(light_1.x), srgbEncode_0(light_1.y), srgbEncode_0(light_1.z));
}

struct pixelOutput_0
{
    @location(0) output_0 : vec4<f32>,
};

struct pixelInput_0
{
    @location(0) q_1 : vec2<f32>,
};

@fragment
fn fs( _S11 : pixelInput_0, @builtin(position) position_0 : vec4<f32>) -> pixelOutput_0
{
    var planesAndStage_0 : i32 = i32(uniforms_0.chroma_0.z + 0.5f);
    var planes_0 : i32 = (planesAndStage_0 & (i32(3)));
    var lutStage_0 : i32 = (planesAndStage_0 >> (u32(2)));
    var orientationAndSize_0 : i32 = i32(uniforms_0.chroma_0.w + 0.5f);
    var orientation_0 : i32 = (orientationAndSize_0 & (i32(7)));
    var lutSize_0 : f32 = f32((orientationAndSize_0 >> (u32(3))));
    var uv_0 : vec2<f32> = uniforms_0.map_0.xy + unturn_0(_S11.q_1, (orientation_0 & (i32(3))), ((orientation_0 & (i32(4)))) != i32(0)) * uniforms_0.map_0.zw;
    var ycbcr_0 : vec3<f32>;
    var alpha_0 : f32;
    if(planes_0 == i32(1))
    {
        var _S12 : vec4<f32> = (textureSampleLevel((plane0_texture_0), (plane0_sampler_0), (uv_0), (0.0f)));
        ycbcr_0 = _S12.xyz;
        alpha_0 = _S12.w;
    }
    else
    {
        var w0_0 : u32;
        var h0_0 : u32;
        {var dim = textureDimensions((plane0_texture_0));((w0_0)) = dim.x;((h0_0)) = dim.y;};
        var w1_0 : u32;
        var h1_0 : u32;
        {var dim = textureDimensions((plane1_texture_0));((w1_0)) = dim.x;((h1_0)) = dim.y;};
        var lumaSize_0 : vec2<f32> = vec2<f32>(f32(w0_0), f32(h0_0));
        var chromaSize_0 : vec2<f32> = vec2<f32>(f32(w1_0), f32(h1_0));
        var cuv_0 : vec2<f32> = (uv_0 + uniforms_0.chroma_0.xy) * lumaSize_0 / (max(floor(lumaSize_0 / chromaSize_0 + vec2<f32>(0.5f)), vec2<f32>(1.0f, 1.0f)) * chromaSize_0);
        ycbcr_0[i32(0)] = (textureSampleLevel((plane0_texture_0), (plane0_sampler_0), (uv_0), (0.0f))).x;
        if(planes_0 == i32(2))
        {
            var _S13 : vec2<f32> = (textureSampleLevel((plane1_texture_0), (plane1_sampler_0), (cuv_0), (0.0f))).xy;
            ycbcr_0.y = _S13.x;
            ycbcr_0.z = _S13.y;
        }
        else
        {
            ycbcr_0[i32(1)] = (textureSampleLevel((plane1_texture_0), (plane1_sampler_0), (cuv_0), (0.0f))).x;
            ycbcr_0[i32(2)] = (textureSampleLevel((plane2_texture_0), (plane2_sampler_0), (cuv_0), (0.0f))).x;
        }
        alpha_0 = 1.0f;
    }
    var rgb_0 : vec3<f32> = vec3<f32>(dot(uniforms_0.rowR_0.xyz, ycbcr_0) + uniforms_0.rowR_0.w, dot(uniforms_0.rowG_0.xyz, ycbcr_0) + uniforms_0.rowG_0.w, dot(uniforms_0.rowB_0.xyz, ycbcr_0) + uniforms_0.rowB_0.w);
    var rgb_1 : vec3<f32>;
    if(lutStage_0 == i32(1))
    {
        rgb_1 = lutSample_0(rgb_0, lutSize_0);
    }
    else
    {
        rgb_1 = rgb_0;
    }
    var transfer_0 : i32 = i32(uniforms_0.tone_0.x);
    var hdrTarget_0 : bool = ((uniforms_0.extra_0.y) > 0.5f);
    var white_0 : f32 = uniforms_0.extra_0.x;
    var headroom_1 : f32;
    if(hdrTarget_0)
    {
        headroom_1 = uniforms_0.tone_0.w / white_0;
    }
    else
    {
        headroom_1 = 1.0f;
    }
    var c_2 : vec3<f32>;
    if(transfer_0 == i32(0))
    {
        var c_3 : vec3<f32> = clamp(rgb_1, vec3<f32>(0.0f), vec3<f32>(1.0f));
        if(lutStage_0 == i32(2))
        {
            c_2 = lutSample_0(c_3, lutSize_0);
        }
        else
        {
            c_2 = c_3;
        }
        var _S14 : pixelOutput_0 = pixelOutput_0( vec4<f32>(c_2, alpha_0) );
        return _S14;
    }
    var _S15 : bool = transfer_0 == i32(1);
    var light_2 : vec3<f32>;
    if(_S15)
    {
        light_2 = pow(clamp(rgb_1, vec3<f32>(0.0f), vec3<f32>(1.0f)), vec3<f32>(2.4000000953674316f));
    }
    else
    {
        if(transfer_0 == i32(2))
        {
            var c_4 : vec3<f32> = clamp(rgb_1, vec3<f32>(0.0f), vec3<f32>(1.0f));
            light_2 = vec3<f32>(pqToNits_0(c_4.x), pqToNits_0(c_4.y), pqToNits_0(c_4.z)) / vec3<f32>(white_0);
        }
        else
        {
            if(transfer_0 == i32(3))
            {
                var lw_0 : f32 = uniforms_0.extra_0.z;
                var c_5 : vec3<f32> = clamp(rgb_1, vec3<f32>(0.0f), vec3<f32>(1.0f));
                var scene_0 : vec3<f32> = vec3<f32>(hlgToScene_0(c_5.x), hlgToScene_0(c_5.y), hlgToScene_0(c_5.z));
                light_2 = scene_0 * vec3<f32>((lw_0 * pow(max(dot(vec3<f32>(0.26269999146461487f, 0.67799997329711914f, 0.059300001710653305f), scene_0), 9.99999997475242708e-07f), 1.2000000476837158f + 0.41999998688697815f * ((log( (lw_0 / 1000.0f) ) * f32( 0.43429448190325182765112891891661) )) - 1.0f))) / vec3<f32>(white_0);
            }
            else
            {
                light_2 = rgb_1 * vec3<f32>(uniforms_0.extra_0.w);
            }
        }
    }
    var light_3 : vec3<f32> = primariesTo709_0(light_2, i32(uniforms_0.tone_0.y));
    if(_S15)
    {
        var c_6 : vec3<f32> = pow(clamp(light_3, vec3<f32>(0.0f), vec3<f32>(1.0f)), vec3<f32>(0.4166666567325592f));
        if(lutStage_0 == i32(2))
        {
            c_2 = lutSample_0(c_6, lutSize_0);
        }
        else
        {
            c_2 = c_6;
        }
        var _S16 : pixelOutput_0 = pixelOutput_0( vec4<f32>(c_2, alpha_0) );
        return _S16;
    }
    var peak_1 : f32 = uniforms_0.tone_0.z;
    var target_1 : f32 = uniforms_0.tone_0.w;
    var _S17 : vec3<f32> = vec3<f32>(0.0f);
    var _S18 : vec3<f32> = max(light_3, _S17);
    var m_0 : f32 = max(_S18.x, max(_S18.y, _S18.z)) * white_0;
    var _S19 : bool;
    if((m_0 > 0.0f))
    {
        _S19 = (peak_1 > target_1);
    }
    else
    {
        _S19 = false;
    }
    if(_S19)
    {
        c_2 = _S18 * vec3<f32>((eetf_0(m_0, peak_1, target_1) / m_0));
    }
    else
    {
        c_2 = min(_S18, vec3<f32>((target_1 / white_0)));
    }
    var encoded_1 : vec3<f32> = vec3<f32>(srgbEncode_0(c_2.x), srgbEncode_0(c_2.y), srgbEncode_0(c_2.z));
    var encoded_2 : vec3<f32>;
    if(!hdrTarget_0)
    {
        encoded_2 = clamp(encoded_1, _S17, vec3<f32>(1.0f));
    }
    else
    {
        encoded_2 = encoded_1;
    }
    if(lutStage_0 == i32(2))
    {
        encoded_2 = displayLut_0(encoded_2, lutSize_0, headroom_1);
    }
    var _S20 : pixelOutput_0 = pixelOutput_0( vec4<f32>(encoded_2, alpha_0) );
    return _S20;
}

