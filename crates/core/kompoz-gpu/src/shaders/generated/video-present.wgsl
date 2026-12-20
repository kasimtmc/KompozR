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

fn srgbDecode_0( e_0 : f32) -> f32
{
    var a_0 : f32 = abs(e_0);
    var v_0 : f32;
    if((a_0 <= 0.040449999272823334f))
    {
        v_0 = a_0 / 12.920000076293945f;
    }
    else
    {
        v_0 = pow((a_0 + 0.054999999701976776f) / 1.0549999475479126f, 2.4000000953674316f);
    }
    if((e_0 < 0.0f))
    {
        v_0 = - v_0;
    }
    else
    {
    }
    return v_0;
}

fn srgbEncode_0( v_1 : f32) -> f32
{
    var a_1 : f32 = abs(v_1);
    var e_1 : f32;
    if((a_1 <= 0.0031308000907301903f))
    {
        e_1 = a_1 * 12.920000076293945f;
    }
    else
    {
        e_1 = 1.0549999475479126f * pow(a_1, 0.4166666567325592f) - 0.054999999701976776f;
    }
    if((v_1 < 0.0f))
    {
        e_1 = - e_1;
    }
    else
    {
    }
    return e_1;
}

fn nitsToPq_0( nits_0 : f32) -> f32
{
    var y_0 : f32 = pow(clamp(nits_0 / 10000.0f, 0.0f, 1.0f), 0.1593017578125f);
    return pow((0.8359375f + 18.8515625f * y_0) / (1.0f + 18.6875f * y_0), 78.84375f);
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
fn present( _S1 : pixelInput_0, @builtin(position) position_0 : vec4<f32>) -> pixelOutput_0
{
    var _S2 : vec4<f32> = (textureSampleLevel((plane0_texture_0), (plane0_sampler_0), (uniforms_0.map_0.xy + unturn_0(_S1.q_1, (i32(uniforms_0.chroma_0.w) & (i32(3))), false) * uniforms_0.map_0.zw), (0.0f)));
    var encoding_0 : i32 = i32(uniforms_0.tone_0.x);
    if(encoding_0 == i32(3))
    {
        var _S3 : pixelOutput_0 = pixelOutput_0( _S2 );
        return _S3;
    }
    if(encoding_0 == i32(4))
    {
        var _S4 : f32 = _S2.w;
        var a_2 : f32;
        if((_S4 > 0.0f))
        {
            a_2 = _S4;
        }
        else
        {
            a_2 = 1.0f;
        }
        var c_0 : vec3<f32> = _S2.xyz / vec3<f32>(a_2);
        var l_0 : vec3<f32> = vec3<f32>(srgbDecode_0(c_0.x), srgbDecode_0(c_0.y), srgbDecode_0(c_0.z));
        var p3_0 : vec3<f32> = saturate(vec3<f32>(dot(vec3<f32>(0.82246202230453491f, 0.17753799259662628f, 0.0f), l_0), dot(vec3<f32>(0.033194199204444885f, 0.96680581569671631f, 0.0f), l_0), dot(vec3<f32>(0.017082599923014641f, 0.072397403419017792f, 0.91052001714706421f), l_0)));
        var _S5 : pixelOutput_0 = pixelOutput_0( vec4<f32>(vec3<f32>(srgbEncode_0(p3_0.x), srgbEncode_0(p3_0.y), srgbEncode_0(p3_0.z)) * vec3<f32>(a_2), _S4) );
        return _S5;
    }
    var light_0 : vec3<f32> = vec3<f32>(srgbDecode_0(_S2.x), srgbDecode_0(_S2.y), srgbDecode_0(_S2.z));
    var white_0 : f32 = uniforms_0.extra_0.x;
    if(encoding_0 == i32(0))
    {
        var _S6 : pixelOutput_0 = pixelOutput_0( vec4<f32>(light_0 * vec3<f32>((white_0 / 80.0f)), _S2.w) );
        return _S6;
    }
    else
    {
        if(encoding_0 == i32(1))
        {
            var _S7 : pixelOutput_0 = pixelOutput_0( vec4<f32>(light_0, _S2.w) );
            return _S7;
        }
    }
    var nits_1 : vec3<f32> = max(vec3<f32>(dot(vec3<f32>(0.62740391492843628f, 0.32928299903869629f, 0.043313100934028625f), light_0), dot(vec3<f32>(0.069097302854061127f, 0.9195404052734375f, 0.011362300254404545f), light_0), dot(vec3<f32>(0.016391400247812271f, 0.088013298809528351f, 0.89559531211853027f), light_0)), vec3<f32>(0.0f)) * vec3<f32>(white_0);
    var _S8 : pixelOutput_0 = pixelOutput_0( vec4<f32>(nitsToPq_0(nits_1.x), nitsToPq_0(nits_1.y), nitsToPq_0(nits_1.z), _S2.w) );
    return _S8;
}

