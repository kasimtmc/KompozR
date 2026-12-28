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

fn chromaSample_0( plane_texture_0 : texture_2d<f32>,  plane_sampler_0 : sampler,  uv_0 : vec2<f32>) -> vec4<f32>
{
    var w_0 : u32;
    var h_0 : u32;
    {var dim = textureDimensions((plane_texture_0));((w_0)) = dim.x;((h_0)) = dim.y;};
    var last_0 : vec2<f32> = vec2<f32>(f32(w_0) - 1.0f, f32(h_0) - 1.0f);
    var p_0 : vec2<f32> = clamp(uv_0 * vec2<f32>(f32(w_0), f32(h_0)) - vec2<f32>(0.5f), vec2<f32>(0.0f, 0.0f), last_0);
    var f0_0 : vec2<f32> = floor(p_0);
    var _S1 : vec2<i32> = vec2<i32>(f0_0);
    var _S2 : vec2<i32> = vec2<i32>(min(f0_0 + vec2<f32>(1.0f), last_0));
    var f_0 : vec2<f32> = p_0 - f0_0;
    var _S3 : vec4<f32> = (textureLoad((plane_texture_0), (_S1), 0));
    var _S4 : vec4<f32> = (textureLoad((plane_texture_0), (vec2<i32>(_S2.x, _S1.y)), 0));
    var _S5 : vec4<f32> = (textureLoad((plane_texture_0), (vec2<i32>(_S1.x, _S2.y)), 0));
    var _S6 : vec4<f32> = (textureLoad((plane_texture_0), (_S2), 0));
    var _S7 : vec4<f32> = vec4<f32>(f_0.x);
    var top_0 : vec4<f32> = _S3 + (_S4 - _S3) * _S7;
    return top_0 + (_S5 + (_S6 - _S5) * _S7 - top_0) * vec4<f32>(f_0.y);
}

fn bt709ToLinear_0( v_0 : f32) -> f32
{
    var _S8 : f32 = max(v_0, 0.0f);
    var _S9 : f32;
    if((_S8 < 0.081000000238418579f))
    {
        _S9 = _S8 / 4.5f;
    }
    else
    {
        _S9 = pow((_S8 + 0.098999999463558197f) / 1.0989999771118164f, 2.2222223281860352f);
    }
    return _S9;
}

fn pqToNits_0( e_0 : f32) -> f32
{
    var p_1 : f32 = pow(clamp(e_0, 0.0f, 1.0f), 0.012683313339948654f);
    return 10000.0f * pow(max(p_1 - 0.8359375f, 0.0f) / (18.8515625f - 18.6875f * p_1), 6.2773947715759277f);
}

fn hlgToScene_0( e_1 : f32) -> f32
{
    var _S10 : f32 = max(e_1, 0.0f);
    var _S11 : f32;
    if((_S10 <= 0.5f))
    {
        _S11 = _S10 * _S10 / 3.0f;
    }
    else
    {
        _S11 = (exp((_S10 - 0.55991071462631226f) / 0.1788327693939209f) + 0.28466892242431641f) / 12.0f;
    }
    return _S11;
}

fn srgbDecode_0( e_2 : f32) -> f32
{
    var a_0 : f32 = abs(e_2);
    var v_1 : f32;
    if((a_0 <= 0.040449999272823334f))
    {
        v_1 = a_0 / 12.920000076293945f;
    }
    else
    {
        v_1 = pow((a_0 + 0.054999999701976776f) / 1.0549999475479126f, 2.4000000953674316f);
    }
    if((e_2 < 0.0f))
    {
        v_1 = - v_1;
    }
    return v_1;
}

fn stepToLinear_0( v_2 : f32,  curve_0 : i32) -> f32
{
    if(curve_0 == i32(0))
    {
        return bt709ToLinear_0(v_2);
    }
    else
    {
        if(curve_0 == i32(1))
        {
            return pqToNits_0(v_2) / 10000.0f;
        }
        else
        {
            if(curve_0 == i32(2))
            {
                return hlgToScene_0(v_2);
            }
            else
            {
                if(curve_0 == i32(4))
                {
                    return pow(max(v_2, 0.0f), 2.2000000476837158f);
                }
                else
                {
                    if(curve_0 == i32(5))
                    {
                        return pow(max(v_2, 0.0f), 2.7999999523162842f);
                    }
                    else
                    {
                        var _S12 : f32;
                        if(curve_0 == i32(6))
                        {
                            if((v_2 < 0.091300003230571747f))
                            {
                                _S12 = v_2 / 4.0f;
                            }
                            else
                            {
                                _S12 = pow((v_2 + 0.11150000244379044f) / 1.1115000247955322f, 2.2222223281860352f);
                            }
                            return _S12;
                        }
                        else
                        {
                            if(curve_0 == i32(7))
                            {
                                return pow(10.0f, 2.0f * (max(v_2, 0.0f) - 1.0f));
                            }
                            else
                            {
                                if(curve_0 == i32(8))
                                {
                                    return pow(10.0f, 2.5f * (max(v_2, 0.0f) - 1.0f));
                                }
                                else
                                {
                                    if(curve_0 == i32(9))
                                    {
                                        if((v_2 < 0.0f))
                                        {
                                            _S12 = - bt709ToLinear_0(- v_2);
                                        }
                                        else
                                        {
                                            _S12 = bt709ToLinear_0(v_2);
                                        }
                                        return _S12;
                                    }
                                    else
                                    {
                                        if(curve_0 == i32(10))
                                        {
                                            if((v_2 < 0.0f))
                                            {
                                                _S12 = - bt709ToLinear_0(-4.0f * v_2) / 4.0f;
                                            }
                                            else
                                            {
                                                _S12 = bt709ToLinear_0(v_2);
                                            }
                                            return _S12;
                                        }
                                        else
                                        {
                                            if(curve_0 == i32(11))
                                            {
                                                return srgbDecode_0(v_2);
                                            }
                                            else
                                            {
                                                if(curve_0 == i32(12))
                                                {
                                                    return 1.0910416841506958f * pow(max(v_2, 0.0f), 2.5999999046325684f);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    return v_2;
}

fn bt709FromLinear_0( l_0 : f32) -> f32
{
    var _S13 : f32 = max(l_0, 0.0f);
    var _S14 : f32;
    if((_S13 < 0.017999999225139618f))
    {
        _S14 = _S13 * 4.5f;
    }
    else
    {
        _S14 = 1.0989999771118164f * pow(_S13, 0.44999998807907104f) - 0.098999999463558197f;
    }
    return _S14;
}

fn nitsToPq_0( nits_0 : f32) -> f32
{
    var y_0 : f32 = pow(clamp(nits_0 / 10000.0f, 0.0f, 1.0f), 0.1593017578125f);
    return pow((0.8359375f + 18.8515625f * y_0) / (1.0f + 18.6875f * y_0), 78.84375f);
}

fn sceneToHlg_0( l_1 : f32) -> f32
{
    var _S15 : f32 = max(l_1, 0.0f);
    var _S16 : f32;
    if((_S15 <= 0.083333335816860199f))
    {
        _S16 = sqrt(3.0f * _S15);
    }
    else
    {
        _S16 = min(0.1788327693939209f * log(12.0f * _S15 - 0.28466892242431641f) + 0.55991071462631226f, 1.0f);
    }
    return _S16;
}

fn srgbEncode_0( v_3 : f32) -> f32
{
    var a_1 : f32 = abs(v_3);
    var e_3 : f32;
    if((a_1 <= 0.0031308000907301903f))
    {
        e_3 = a_1 * 12.920000076293945f;
    }
    else
    {
        e_3 = 1.0549999475479126f * pow(a_1, 0.4166666567325592f) - 0.054999999701976776f;
    }
    if((v_3 < 0.0f))
    {
        e_3 = - e_3;
    }
    return e_3;
}

fn stepFromLinear_0( l_2 : f32,  curve_1 : i32) -> f32
{
    if(curve_1 == i32(0))
    {
        return bt709FromLinear_0(l_2);
    }
    else
    {
        if(curve_1 == i32(1))
        {
            return nitsToPq_0(l_2 * 10000.0f);
        }
        else
        {
            if(curve_1 == i32(2))
            {
                return sceneToHlg_0(l_2);
            }
            else
            {
                if(curve_1 == i32(4))
                {
                    return pow(max(l_2, 0.0f), 0.45454543828964233f);
                }
                else
                {
                    if(curve_1 == i32(5))
                    {
                        return pow(max(l_2, 0.0f), 0.3571428656578064f);
                    }
                    else
                    {
                        var _S17 : f32;
                        if(curve_1 == i32(6))
                        {
                            if((l_2 < 0.022800000384449959f))
                            {
                                _S17 = l_2 * 4.0f;
                            }
                            else
                            {
                                _S17 = 1.1115000247955322f * pow(l_2, 0.44999998807907104f) - 0.11150000244379044f;
                            }
                            return _S17;
                        }
                        else
                        {
                            if(curve_1 == i32(7))
                            {
                                return max(1.0f + ((log( (max(l_2, 0.0099999997764825821f)) ) * f32( 0.43429448190325182765112891891661) )) / 2.0f, 0.0f);
                            }
                            else
                            {
                                if(curve_1 == i32(8))
                                {
                                    return max(1.0f + ((log( (max(l_2, 0.0031622776295989752f)) ) * f32( 0.43429448190325182765112891891661) )) / 2.5f, 0.0f);
                                }
                                else
                                {
                                    if(curve_1 == i32(9))
                                    {
                                        if((l_2 < 0.0f))
                                        {
                                            _S17 = - bt709FromLinear_0(- l_2);
                                        }
                                        else
                                        {
                                            _S17 = bt709FromLinear_0(l_2);
                                        }
                                        return _S17;
                                    }
                                    else
                                    {
                                        if(curve_1 == i32(10))
                                        {
                                            if((l_2 < 0.0f))
                                            {
                                                _S17 = - bt709FromLinear_0(-4.0f * l_2) / 4.0f;
                                            }
                                            else
                                            {
                                                _S17 = bt709FromLinear_0(l_2);
                                            }
                                            return _S17;
                                        }
                                        else
                                        {
                                            if(curve_1 == i32(11))
                                            {
                                                return srgbEncode_0(l_2);
                                            }
                                            else
                                            {
                                                if(curve_1 == i32(12))
                                                {
                                                    return pow(max(l_2, 0.0f) * 48.0f / 52.369998931884766f, 0.38461539149284363f);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    return l_2;
}

fn matrixStep_0( ycbcr_0 : vec3<f32>,  step_0 : i32) -> vec3<f32>
{
    var _S18 : f32 = uniforms_0.rowR_0.x * ycbcr_0.x + uniforms_0.rowR_0.w;
    var _S19 : f32 = uniforms_0.rowG_0.y * ycbcr_0.y + uniforms_0.rowG_0.w;
    var _S20 : f32 = uniforms_0.rowB_0.z * ycbcr_0.z + uniforms_0.rowB_0.w;
    var n_0 : vec3<f32> = vec3<f32>(_S18, _S19, _S20);
    if((step_0 <= i32(13)))
    {
        var curve_2 : i32 = step_0 - i32(1);
        var kr_0 : f32 = uniforms_0.rowR_0.y;
        var kb_0 : f32 = uniforms_0.rowR_0.z;
        var _S21 : f32 = _S19 * 2.0f;
        var _S22 : f32;
        if((_S19 < 0.0f))
        {
            _S22 = uniforms_0.rowG_0.x;
        }
        else
        {
            _S22 = uniforms_0.rowG_0.z;
        }
        var b_0 : f32 = _S18 + _S21 * _S22;
        var _S23 : f32 = _S20 * 2.0f;
        if((_S20 < 0.0f))
        {
            _S22 = uniforms_0.rowB_0.x;
        }
        else
        {
            _S22 = uniforms_0.rowB_0.y;
        }
        var r_0 : f32 = _S18 + _S23 * _S22;
        return vec3<f32>(r_0, stepFromLinear_0((stepToLinear_0(_S18, curve_2) - kr_0 * stepToLinear_0(r_0, curve_2) - kb_0 * stepToLinear_0(b_0, curve_2)) / (1.0f - kr_0 - kb_0), curve_2), b_0);
    }
    else
    {
        if((step_0 <= i32(15)))
        {
            var hlg_0 : bool = step_0 == i32(15);
            var curve_3 : i32;
            if(hlg_0)
            {
                curve_3 = i32(2);
            }
            else
            {
                curve_3 = i32(1);
            }
            var lmsE_0 : vec3<f32>;
            if(hlg_0)
            {
                lmsE_0 = vec3<f32>(dot(vec3<f32>(1.0f, 0.015718579292297363f, 0.20958106219768524f), n_0), dot(vec3<f32>(1.0f, -0.015718579292297363f, -0.20958106219768524f), n_0), dot(vec3<f32>(1.0f, 1.0212711095809937f, -0.605274498462677f), n_0));
            }
            else
            {
                lmsE_0 = vec3<f32>(dot(vec3<f32>(1.0f, 0.0086090369150042534f, 0.11102962493896484f), n_0), dot(vec3<f32>(1.0f, -0.0086090369150042534f, -0.11102962493896484f), n_0), dot(vec3<f32>(1.0f, 0.56003135442733765f, -0.32062718272209167f), n_0));
            }
            var lms_0 : vec3<f32> = vec3<f32>(stepToLinear_0(lmsE_0.x, curve_3), stepToLinear_0(lmsE_0.y, curve_3), stepToLinear_0(lmsE_0.z, curve_3));
            return vec3<f32>(stepFromLinear_0(dot(vec3<f32>(3.4366066455841064f, -2.5064520835876465f, 0.069845423102378845f), lms_0), curve_3), stepFromLinear_0(dot(vec3<f32>(-0.79132956266403198f, 1.9836004972457886f, -0.19227088987827301f), lms_0), curve_3), stepFromLinear_0(dot(vec3<f32>(-0.025949899107217789f, -0.098913714289665222f, 1.1248636245727539f), lms_0), curve_3));
        }
    }
    var c_0 : vec3<f32> = round(n_0);
    var _S24 : f32 = c_0.y;
    var t_0 : f32 = c_0.x - floor(_S24 * 0.5f);
    var _S25 : f32 = c_0.z;
    var b_1 : f32 = t_0 - floor(_S25 * 0.5f);
    var _S26 : vec3<f32> = vec3<f32>(uniforms_0.rowR_0.y);
    return clamp(vec3<f32>(b_1 + _S25, t_0 + _S24, b_1), vec3<f32>(0.0f), _S26) / _S26;
}

fn lutSample_0( c_1 : vec3<f32>,  n_1 : f32) -> vec3<f32>
{
    var _S27 : f32 = n_1 - 1.0f;
    var p_2 : vec3<f32> = clamp(c_1, vec3<f32>(0.0f), vec3<f32>(1.0f)) * vec3<f32>(_S27);
    var _S28 : f32 = p_2.z;
    var b0_0 : f32 = floor(_S28);
    var _S29 : f32 = p_2.x + 0.5f;
    var _S30 : f32 = p_2.y + 0.5f;
    var _S31 : f32 = n_1 * n_1;
    return mix((textureSampleLevel((lut_texture_0), (lut_sampler_0), (vec2<f32>((_S29 + b0_0 * n_1) / _S31, _S30 / n_1)), (0.0f))).xyz, (textureSampleLevel((lut_texture_0), (lut_sampler_0), (vec2<f32>((_S29 + min(b0_0 + 1.0f, _S27) * n_1) / _S31, _S30 / n_1)), (0.0f))).xyz, vec3<f32>((_S28 - b0_0)));
}

fn sdrLight_0( v_4 : f32,  curve_4 : i32) -> f32
{
    var extended_0 : bool;
    if(curve_4 == i32(9))
    {
        extended_0 = true;
    }
    else
    {
        extended_0 = curve_4 == i32(10);
    }
    var _S32 : bool;
    if(curve_4 == i32(0))
    {
        _S32 = true;
    }
    else
    {
        _S32 = curve_4 == i32(6);
    }
    if(_S32)
    {
        _S32 = true;
    }
    else
    {
        if(extended_0)
        {
            _S32 = (v_4 >= 0.0f);
        }
        else
        {
            _S32 = false;
        }
        if(_S32)
        {
            _S32 = (v_4 <= 1.0f);
        }
        else
        {
            _S32 = false;
        }
    }
    if(_S32)
    {
        return pow(clamp(v_4, 0.0f, 1.0f), 2.4000000953674316f);
    }
    var _S33 : f32;
    if(extended_0)
    {
        _S33 = v_4;
    }
    else
    {
        _S33 = clamp(v_4, 0.0f, 1.0f);
    }
    return stepToLinear_0(_S33, curve_4);
}

fn primariesTo709_0( c_2 : vec3<f32>,  primaries_0 : i32) -> vec3<f32>
{
    if(primaries_0 == i32(1))
    {
        return vec3<f32>(dot(vec3<f32>(1.6604909896850586f, -0.58764111995697021f, -0.072849899530410767f), c_2), dot(vec3<f32>(-0.12455049902200699f, 1.1328998804092407f, -0.0083494000136852264f), c_2), dot(vec3<f32>(-0.018150800839066505f, -0.10057889670133591f, 1.1187297105789185f), c_2));
    }
    else
    {
        if(primaries_0 == i32(2))
        {
            return vec3<f32>(dot(vec3<f32>(1.2249401807785034f, -0.22494019567966461f, 0.0f), c_2), dot(vec3<f32>(-0.04205700010061264f, 1.0420570373535156f, 0.0f), c_2), dot(vec3<f32>(-0.019637599587440491f, -0.078635998070240021f, 1.0982736349105835f), c_2));
        }
        else
        {
            if(primaries_0 == i32(3))
            {
                return vec3<f32>(dot(vec3<f32>(0.93954211473464966f, 0.050181400030851364f, 0.010276599787175655f), c_2), dot(vec3<f32>(0.017772199586033821f, 0.96579289436340332f, 0.016434900462627411f), c_2), dot(vec3<f32>(-0.0016216000076383352f, -0.0043696998618543148f, 1.0059913396835327f), c_2));
            }
            else
            {
                if(primaries_0 == i32(4))
                {
                    return vec3<f32>(dot(vec3<f32>(1.0440431833267212f, -0.044043198227882385f, 0.0f), c_2), c_2.y, dot(vec3<f32>(0.0f, 0.011793400160968304f, 0.98820662498474121f), c_2));
                }
                else
                {
                    if(primaries_0 == i32(5))
                    {
                        return vec3<f32>(dot(vec3<f32>(1.4861568212509155f, -0.40355488657951355f, -0.082601942121982574f), c_2), dot(vec3<f32>(-0.025101108476519585f, 0.95402467250823975f, 0.071076422929763794f), c_2), dot(vec3<f32>(-0.027224002406001091f, -0.044095233082771301f, 1.0713192224502563f), c_2));
                    }
                    else
                    {
                        if(primaries_0 == i32(6))
                        {
                            return vec3<f32>(dot(vec3<f32>(1.3461759090423584f, -0.33919507265090942f, -0.0069808443076908588f), c_2), dot(vec3<f32>(-0.047351021319627762f, 1.0660514831542969f, -0.018700510263442993f), c_2), dot(vec3<f32>(-0.021664982661604881f, -0.061313100159168243f, 1.0829781293869019f), c_2));
                        }
                        else
                        {
                            if(primaries_0 == i32(7))
                            {
                                return vec3<f32>(dot(vec3<f32>(3.1466577053070068f, -1.6664638519287109f, -0.48019391298294067f), c_2), dot(vec3<f32>(-0.99552160501480103f, 1.955756664276123f, 0.039764873683452606f), c_2), dot(vec3<f32>(0.063594803214073181f, -0.21456322073936462f, 1.1509684324264526f), c_2));
                            }
                            else
                            {
                                if(primaries_0 == i32(8))
                                {
                                    return vec3<f32>(dot(vec3<f32>(1.1575163602828979f, -0.15496237576007843f, -0.0025540280621498823f), c_2), dot(vec3<f32>(-0.041500072926282883f, 1.0455678701400757f, -0.0040678516961634159f), c_2), dot(vec3<f32>(-0.018050039187073708f, -0.078578270971775055f, 1.0966283082962036f), c_2));
                                }
                                else
                                {
                                    if(primaries_0 == i32(9))
                                    {
                                        return vec3<f32>(dot(vec3<f32>(1.0252524614334106f, -0.026547534391283989f, 0.0012950750533491373f), c_2), dot(vec3<f32>(0.019393507391214371f, 0.94802802801132202f, 0.0325784832239151f), c_2), dot(vec3<f32>(-0.0017695316346362233f, -0.0014423226239159703f, 1.0032118558883667f), c_2));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    return c_2;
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
        var _S34 : f32 = 1.0f - ks_0;
        var t_1 : f32 = (e1_0 - ks_0) / _S34;
        var t2_0 : f32 = t_1 * t_1;
        var t3_0 : f32 = t2_0 * t_1;
        var _S35 : f32 = 3.0f * t2_0;
        e2_0 = (2.0f * t3_0 - _S35 + 1.0f) * ks_0 + (t3_0 - 2.0f * t2_0 + t_1) * _S34 + (-2.0f * t3_0 + _S35) * maxLum_0;
    }
    else
    {
        e2_0 = e1_0;
    }
    return pqToNits_0(min(e2_0, 1.0f) * pqPeak_0);
}

fn displayLut_0( encoded_0 : vec3<f32>,  n_2 : f32,  headroom_0 : f32) -> vec3<f32>
{
    if((headroom_0 <= 1.0f))
    {
        return lutSample_0(encoded_0, n_2);
    }
    var _S36 : vec3<f32> = vec3<f32>(headroom_0);
    var light_0 : vec3<f32> = vec3<f32>(srgbDecode_0(encoded_0.x), srgbDecode_0(encoded_0.y), srgbDecode_0(encoded_0.z)) / _S36;
    var e_4 : vec3<f32> = lutSample_0(vec3<f32>(srgbEncode_0(light_0.x), srgbEncode_0(light_0.y), srgbEncode_0(light_0.z)), n_2);
    var light_1 : vec3<f32> = vec3<f32>(srgbDecode_0(e_4.x), srgbDecode_0(e_4.y), srgbDecode_0(e_4.z)) * _S36;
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
fn fs( _S37 : pixelInput_0, @builtin(position) position_0 : vec4<f32>) -> pixelOutput_0
{
    var planesAndStage_0 : i32 = i32(uniforms_0.chroma_0.z + 0.5f);
    var planes_0 : i32 = (planesAndStage_0 & (i32(3)));
    var lutStage_0 : i32 = (((planesAndStage_0 >> (u32(2)))) & (i32(3)));
    var step_1 : i32 = (planesAndStage_0 >> (u32(4)));
    var orientationAndSize_0 : i32 = i32(uniforms_0.chroma_0.w + 0.5f);
    var orientation_0 : i32 = (orientationAndSize_0 & (i32(7)));
    var lutSize_0 : f32 = f32((orientationAndSize_0 >> (u32(3))));
    var uv_1 : vec2<f32> = uniforms_0.map_0.xy + unturn_0(_S37.q_1, (orientation_0 & (i32(3))), ((orientation_0 & (i32(4)))) != i32(0)) * uniforms_0.map_0.zw;
    var ycbcr_1 : vec3<f32>;
    var _S38 : bool = planes_0 == i32(1);
    var alpha_0 : f32;
    if(_S38)
    {
        var _S39 : vec4<f32> = (textureSampleLevel((plane0_texture_0), (plane0_sampler_0), (uv_1), (0.0f)));
        ycbcr_1 = _S39.xyz;
        alpha_0 = _S39.w;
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
        var cuv_0 : vec2<f32> = (uv_1 + uniforms_0.chroma_0.xy) * lumaSize_0 / (max(floor(lumaSize_0 / chromaSize_0 + vec2<f32>(0.5f)), vec2<f32>(1.0f, 1.0f)) * chromaSize_0);
        ycbcr_1[i32(0)] = (textureSampleLevel((plane0_texture_0), (plane0_sampler_0), (uv_1), (0.0f))).x;
        if(planes_0 == i32(2))
        {
            var _S40 : vec4<f32> = chromaSample_0(plane1_texture_0, plane1_sampler_0, cuv_0);
            var _S41 : vec2<f32> = _S40.xy;
            ycbcr_1.y = _S41.x;
            ycbcr_1.z = _S41.y;
        }
        else
        {
            var _S42 : vec4<f32> = chromaSample_0(plane1_texture_0, plane1_sampler_0, cuv_0);
            ycbcr_1[i32(1)] = _S42.x;
            var _S43 : vec4<f32> = chromaSample_0(plane2_texture_0, plane2_sampler_0, cuv_0);
            ycbcr_1[i32(2)] = _S43.x;
        }
        alpha_0 = 1.0f;
    }
    var rgb_0 : vec3<f32>;
    if(step_1 == i32(0))
    {
        rgb_0 = vec3<f32>(dot(uniforms_0.rowR_0.xyz, ycbcr_1) + uniforms_0.rowR_0.w, dot(uniforms_0.rowG_0.xyz, ycbcr_1) + uniforms_0.rowG_0.w, dot(uniforms_0.rowB_0.xyz, ycbcr_1) + uniforms_0.rowB_0.w);
    }
    else
    {
        if(_S38)
        {
            rgb_0 = ycbcr_1.yzx;
        }
        else
        {
            rgb_0 = ycbcr_1;
        }
        rgb_0 = matrixStep_0(rgb_0, step_1);
    }
    if(lutStage_0 == i32(1))
    {
        rgb_0 = lutSample_0(rgb_0, lutSize_0);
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
    var c_3 : vec3<f32>;
    if(transfer_0 == i32(0))
    {
        var c_4 : vec3<f32> = clamp(rgb_0, vec3<f32>(0.0f), vec3<f32>(1.0f));
        if(lutStage_0 == i32(2))
        {
            c_3 = lutSample_0(c_4, lutSize_0);
        }
        else
        {
            c_3 = c_4;
        }
        var _S44 : pixelOutput_0 = pixelOutput_0( vec4<f32>(c_3, alpha_0) );
        return _S44;
    }
    var _S45 : bool = transfer_0 == i32(1);
    var sdr_0 : bool;
    if(_S45)
    {
        sdr_0 = true;
    }
    else
    {
        sdr_0 = (transfer_0 >= i32(5));
    }
    var light_2 : vec3<f32>;
    var curve_5 : i32;
    if(sdr_0)
    {
        if(_S45)
        {
            curve_5 = i32(0);
        }
        else
        {
            curve_5 = transfer_0 - i32(1);
        }
        light_2 = vec3<f32>(sdrLight_0(rgb_0.x, curve_5), sdrLight_0(rgb_0.y, curve_5), sdrLight_0(rgb_0.z, curve_5));
    }
    else
    {
        if(transfer_0 == i32(2))
        {
            var c_5 : vec3<f32> = clamp(rgb_0, vec3<f32>(0.0f), vec3<f32>(1.0f));
            light_2 = vec3<f32>(pqToNits_0(c_5.x), pqToNits_0(c_5.y), pqToNits_0(c_5.z)) / vec3<f32>(white_0);
        }
        else
        {
            if(transfer_0 == i32(3))
            {
                var lw_0 : f32 = uniforms_0.extra_0.z;
                var c_6 : vec3<f32> = clamp(rgb_0, vec3<f32>(0.0f), vec3<f32>(1.0f));
                var scene_0 : vec3<f32> = vec3<f32>(hlgToScene_0(c_6.x), hlgToScene_0(c_6.y), hlgToScene_0(c_6.z));
                light_2 = scene_0 * vec3<f32>((lw_0 * pow(max(dot(vec3<f32>(0.26269999146461487f, 0.67799997329711914f, 0.059300001710653305f), scene_0), 9.99999997475242708e-07f), 1.2000000476837158f + 0.41999998688697815f * ((log( (lw_0 / 1000.0f) ) * f32( 0.43429448190325182765112891891661) )) - 1.0f))) / vec3<f32>(white_0);
            }
            else
            {
                light_2 = rgb_0 * vec3<f32>(uniforms_0.extra_0.w);
            }
        }
    }
    var light_3 : vec3<f32> = primariesTo709_0(light_2, i32(uniforms_0.tone_0.y));
    if(sdr_0)
    {
        var c_7 : vec3<f32> = clamp(light_3, vec3<f32>(0.0f), vec3<f32>(1.0f));
        if(_S45)
        {
            curve_5 = i32(0);
        }
        else
        {
            curve_5 = transfer_0 - i32(1);
        }
        if(curve_5 == i32(0))
        {
            sdr_0 = true;
        }
        else
        {
            sdr_0 = curve_5 == i32(6);
        }
        if(sdr_0)
        {
            sdr_0 = true;
        }
        else
        {
            sdr_0 = curve_5 == i32(9);
        }
        if(sdr_0)
        {
            sdr_0 = true;
        }
        else
        {
            sdr_0 = curve_5 == i32(10);
        }
        if(sdr_0)
        {
            c_3 = pow(c_7, vec3<f32>(0.4166666567325592f));
        }
        else
        {
            c_3 = vec3<f32>(srgbEncode_0(c_7.x), srgbEncode_0(c_7.y), srgbEncode_0(c_7.z));
        }
        if(lutStage_0 == i32(2))
        {
            c_3 = lutSample_0(c_3, lutSize_0);
        }
        var _S46 : pixelOutput_0 = pixelOutput_0( vec4<f32>(c_3, alpha_0) );
        return _S46;
    }
    var peak_1 : f32 = uniforms_0.tone_0.z;
    var target_1 : f32 = uniforms_0.tone_0.w;
    var _S47 : vec3<f32> = vec3<f32>(0.0f);
    var _S48 : vec3<f32> = max(light_3, _S47);
    var m_0 : f32 = max(_S48.x, max(_S48.y, _S48.z)) * white_0;
    if((m_0 > 0.0f))
    {
        sdr_0 = (peak_1 > target_1);
    }
    else
    {
        sdr_0 = false;
    }
    if(sdr_0)
    {
        c_3 = _S48 * vec3<f32>((eetf_0(m_0, peak_1, target_1) / m_0));
    }
    else
    {
        c_3 = min(_S48, vec3<f32>((target_1 / white_0)));
    }
    var encoded_1 : vec3<f32> = vec3<f32>(srgbEncode_0(c_3.x), srgbEncode_0(c_3.y), srgbEncode_0(c_3.z));
    var encoded_2 : vec3<f32>;
    if(!hdrTarget_0)
    {
        encoded_2 = clamp(encoded_1, _S47, vec3<f32>(1.0f));
    }
    else
    {
        encoded_2 = encoded_1;
    }
    if(lutStage_0 == i32(2))
    {
        encoded_2 = displayLut_0(encoded_2, lutSize_0, headroom_1);
    }
    var _S49 : pixelOutput_0 = pixelOutput_0( vec4<f32>(encoded_2, alpha_0) );
    return _S49;
}

