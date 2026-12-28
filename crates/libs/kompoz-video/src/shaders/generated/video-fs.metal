#include <metal_stdlib>
#include <metal_math>
#include <metal_texture>
using namespace metal;
float2 unturn_0(float2 q_0, int turns_0, bool mirrored_0)
{
    thread float2 s_0 = q_0;
    if(turns_0 == int(1))
    {
        s_0 = float2(q_0.y, 1.0f - q_0.x);
    }
    else
    {
        if(turns_0 == int(2))
        {
            s_0 = float2(1.0f - q_0.x, 1.0f - q_0.y);
        }
        else
        {
            if(turns_0 == int(3))
            {
                s_0 = float2(1.0f - q_0.y, q_0.x);
            }
        }
    }
    if(mirrored_0)
    {
        s_0.x = 1.0f - s_0.x;
    }
    return s_0;
}

float4 chromaSample_0(texture2d<float, access::sample> plane_texture_0, sampler plane_sampler_0, float2 uv_0)
{
    thread uint w_0;
    thread uint h_0;
    (*((&w_0)) = (plane_texture_0).get_width(0)),(*((&h_0)) = (plane_texture_0).get_height(0));
    float2 last_0 = float2(float(w_0) - 1.0f, float(h_0) - 1.0f);
    float2 p_0 = clamp(uv_0 * float2(float(w_0), float(h_0)) - float2(0.5f) , float2(0.0f, 0.0f), last_0);
    float2 f0_0 = floor(p_0);
    int2 _S1 = int2(f0_0);
    int2 _S2 = int2(min(f0_0 + float2(1.0f) , last_0));
    float2 f_0 = p_0 - f0_0;
    float4 _S3 = ((plane_texture_0).read(uint2((_S1))));
    float4 _S4 = ((plane_texture_0).read(uint2((int2(_S2.x, _S1.y)))));
    float4 _S5 = ((plane_texture_0).read(uint2((int2(_S1.x, _S2.y)))));
    float4 _S6 = ((plane_texture_0).read(uint2((_S2))));
    float4 _S7 = float4(f_0.x) ;
    float4 top_0 = _S3 + (_S4 - _S3) * _S7;
    return top_0 + (_S5 + (_S6 - _S5) * _S7 - top_0) * float4(f_0.y) ;
}

float bt709ToLinear_0(float v_0)
{
    float _S8 = max(v_0, 0.0f);
    float _S9;
    if(_S8 < 0.081000000238418579f)
    {
        _S9 = _S8 / 4.5f;
    }
    else
    {
        _S9 = pow((_S8 + 0.098999999463558197f) / 1.0989999771118164f, 2.2222223281860352f);
    }
    return _S9;
}

float pqToNits_0(float e_0)
{
    float p_1 = pow(clamp(e_0, 0.0f, 1.0f), 0.012683313339948654f);
    return 10000.0f * pow(max(p_1 - 0.8359375f, 0.0f) / (18.8515625f - 18.6875f * p_1), 6.2773947715759277f);
}

float hlgToScene_0(float e_1)
{
    float _S10 = max(e_1, 0.0f);
    float _S11;
    if(_S10 <= 0.5f)
    {
        _S11 = _S10 * _S10 / 3.0f;
    }
    else
    {
        _S11 = (exp((_S10 - 0.55991071462631226f) / 0.1788327693939209f) + 0.28466892242431641f) / 12.0f;
    }
    return _S11;
}

float srgbDecode_0(float e_2)
{
    float a_0 = abs(e_2);
    float v_1;
    if(a_0 <= 0.040449999272823334f)
    {
        v_1 = a_0 / 12.920000076293945f;
    }
    else
    {
        v_1 = pow((a_0 + 0.054999999701976776f) / 1.0549999475479126f, 2.4000000953674316f);
    }
    if(e_2 < 0.0f)
    {
        v_1 = - v_1;
    }
    return v_1;
}

float stepToLinear_0(float v_2, int curve_0)
{
    if(curve_0 == int(0))
    {
        return bt709ToLinear_0(v_2);
    }
    else
    {
        if(curve_0 == int(1))
        {
            return pqToNits_0(v_2) / 10000.0f;
        }
        else
        {
            if(curve_0 == int(2))
            {
                return hlgToScene_0(v_2);
            }
            else
            {
                if(curve_0 == int(4))
                {
                    return pow(max(v_2, 0.0f), 2.2000000476837158f);
                }
                else
                {
                    if(curve_0 == int(5))
                    {
                        return pow(max(v_2, 0.0f), 2.7999999523162842f);
                    }
                    else
                    {
                        float _S12;
                        if(curve_0 == int(6))
                        {
                            if(v_2 < 0.091300003230571747f)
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
                            if(curve_0 == int(7))
                            {
                                return pow(10.0f, 2.0f * (max(v_2, 0.0f) - 1.0f));
                            }
                            else
                            {
                                if(curve_0 == int(8))
                                {
                                    return pow(10.0f, 2.5f * (max(v_2, 0.0f) - 1.0f));
                                }
                                else
                                {
                                    if(curve_0 == int(9))
                                    {
                                        if(v_2 < 0.0f)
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
                                        if(curve_0 == int(10))
                                        {
                                            if(v_2 < 0.0f)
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
                                            if(curve_0 == int(11))
                                            {
                                                return srgbDecode_0(v_2);
                                            }
                                            else
                                            {
                                                if(curve_0 == int(12))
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

float bt709FromLinear_0(float l_0)
{
    float _S13 = max(l_0, 0.0f);
    float _S14;
    if(_S13 < 0.017999999225139618f)
    {
        _S14 = _S13 * 4.5f;
    }
    else
    {
        _S14 = 1.0989999771118164f * pow(_S13, 0.44999998807907104f) - 0.098999999463558197f;
    }
    return _S14;
}

float nitsToPq_0(float nits_0)
{
    float y_0 = pow(clamp(nits_0 / 10000.0f, 0.0f, 1.0f), 0.1593017578125f);
    return pow((0.8359375f + 18.8515625f * y_0) / (1.0f + 18.6875f * y_0), 78.84375f);
}

float sceneToHlg_0(float l_1)
{
    float _S15 = max(l_1, 0.0f);
    float _S16;
    if(_S15 <= 0.083333335816860199f)
    {
        _S16 = sqrt(3.0f * _S15);
    }
    else
    {
        _S16 = min(0.1788327693939209f * log(12.0f * _S15 - 0.28466892242431641f) + 0.55991071462631226f, 1.0f);
    }
    return _S16;
}

float srgbEncode_0(float v_3)
{
    float a_1 = abs(v_3);
    float e_3;
    if(a_1 <= 0.0031308000907301903f)
    {
        e_3 = a_1 * 12.920000076293945f;
    }
    else
    {
        e_3 = 1.0549999475479126f * pow(a_1, 0.4166666567325592f) - 0.054999999701976776f;
    }
    if(v_3 < 0.0f)
    {
        e_3 = - e_3;
    }
    return e_3;
}

float stepFromLinear_0(float l_2, int curve_1)
{
    if(curve_1 == int(0))
    {
        return bt709FromLinear_0(l_2);
    }
    else
    {
        if(curve_1 == int(1))
        {
            return nitsToPq_0(l_2 * 10000.0f);
        }
        else
        {
            if(curve_1 == int(2))
            {
                return sceneToHlg_0(l_2);
            }
            else
            {
                if(curve_1 == int(4))
                {
                    return pow(max(l_2, 0.0f), 0.45454543828964233f);
                }
                else
                {
                    if(curve_1 == int(5))
                    {
                        return pow(max(l_2, 0.0f), 0.3571428656578064f);
                    }
                    else
                    {
                        float _S17;
                        if(curve_1 == int(6))
                        {
                            if(l_2 < 0.022800000384449959f)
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
                            if(curve_1 == int(7))
                            {
                                return max(1.0f + log10(max(l_2, 0.0099999997764825821f)) / 2.0f, 0.0f);
                            }
                            else
                            {
                                if(curve_1 == int(8))
                                {
                                    return max(1.0f + log10(max(l_2, 0.0031622776295989752f)) / 2.5f, 0.0f);
                                }
                                else
                                {
                                    if(curve_1 == int(9))
                                    {
                                        if(l_2 < 0.0f)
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
                                        if(curve_1 == int(10))
                                        {
                                            if(l_2 < 0.0f)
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
                                            if(curve_1 == int(11))
                                            {
                                                return srgbEncode_0(l_2);
                                            }
                                            else
                                            {
                                                if(curve_1 == int(12))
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

struct Uniforms_0
{
    float4 toClip_0;
    float4 map_0;
    float4 rowR_0;
    float4 rowG_0;
    float4 rowB_0;
    float4 chroma_0;
    float4 tone_0;
    float4 extra_0;
};

struct KernelContext_0
{
    Uniforms_0 constant* uniforms_0;
    texture2d<float, access::sample> plane0_texture_0;
    sampler plane0_sampler_0;
    texture2d<float, access::sample> plane1_texture_0;
    sampler plane1_sampler_0;
    texture2d<float, access::sample> plane2_texture_0;
    sampler plane2_sampler_0;
    texture2d<float, access::sample> lut_texture_0;
    sampler lut_sampler_0;
};

float3 matrixStep_0(float3 ycbcr_0, int step_0, KernelContext_0 thread* kernelContext_0)
{
    float _S18 = kernelContext_0->uniforms_0->rowR_0.x * ycbcr_0.x + kernelContext_0->uniforms_0->rowR_0.w;
    float _S19 = kernelContext_0->uniforms_0->rowG_0.y * ycbcr_0.y + kernelContext_0->uniforms_0->rowG_0.w;
    float _S20 = kernelContext_0->uniforms_0->rowB_0.z * ycbcr_0.z + kernelContext_0->uniforms_0->rowB_0.w;
    float3 n_0 = float3(_S18, _S19, _S20);
    if(step_0 <= int(13))
    {
        int curve_2 = step_0 - int(1);
        float kr_0 = kernelContext_0->uniforms_0->rowR_0.y;
        float kb_0 = kernelContext_0->uniforms_0->rowR_0.z;
        float _S21 = _S19 * 2.0f;
        float _S22;
        if(_S19 < 0.0f)
        {
            _S22 = kernelContext_0->uniforms_0->rowG_0.x;
        }
        else
        {
            _S22 = kernelContext_0->uniforms_0->rowG_0.z;
        }
        float b_0 = _S18 + _S21 * _S22;
        float _S23 = _S20 * 2.0f;
        if(_S20 < 0.0f)
        {
            _S22 = kernelContext_0->uniforms_0->rowB_0.x;
        }
        else
        {
            _S22 = kernelContext_0->uniforms_0->rowB_0.y;
        }
        float r_0 = _S18 + _S23 * _S22;
        return float3(r_0, stepFromLinear_0((stepToLinear_0(_S18, curve_2) - kr_0 * stepToLinear_0(r_0, curve_2) - kb_0 * stepToLinear_0(b_0, curve_2)) / (1.0f - kr_0 - kb_0), curve_2), b_0);
    }
    else
    {
        if(step_0 <= int(15))
        {
            bool hlg_0 = step_0 == int(15);
            int curve_3;
            if(hlg_0)
            {
                curve_3 = int(2);
            }
            else
            {
                curve_3 = int(1);
            }
            float3 lmsE_0;
            if(hlg_0)
            {
                lmsE_0 = float3(dot(float3(1.0f, 0.015718579292297363f, 0.20958106219768524f), n_0), dot(float3(1.0f, -0.015718579292297363f, -0.20958106219768524f), n_0), dot(float3(1.0f, 1.0212711095809937f, -0.605274498462677f), n_0));
            }
            else
            {
                lmsE_0 = float3(dot(float3(1.0f, 0.0086090369150042534f, 0.11102962493896484f), n_0), dot(float3(1.0f, -0.0086090369150042534f, -0.11102962493896484f), n_0), dot(float3(1.0f, 0.56003135442733765f, -0.32062718272209167f), n_0));
            }
            float3 lms_0 = float3(stepToLinear_0(lmsE_0.x, curve_3), stepToLinear_0(lmsE_0.y, curve_3), stepToLinear_0(lmsE_0.z, curve_3));
            return float3(stepFromLinear_0(dot(float3(3.4366066455841064f, -2.5064520835876465f, 0.069845423102378845f), lms_0), curve_3), stepFromLinear_0(dot(float3(-0.79132956266403198f, 1.9836004972457886f, -0.19227088987827301f), lms_0), curve_3), stepFromLinear_0(dot(float3(-0.025949899107217789f, -0.098913714289665222f, 1.1248636245727539f), lms_0), curve_3));
        }
    }
    float3 c_0 = round(n_0);
    float _S24 = c_0.y;
    float t_0 = c_0.x - floor(_S24 * 0.5f);
    float _S25 = c_0.z;
    float b_1 = t_0 - floor(_S25 * 0.5f);
    float3 _S26 = float3(kernelContext_0->uniforms_0->rowR_0.y) ;
    return clamp(float3(b_1 + _S25, t_0 + _S24, b_1), float3(0.0f) , _S26) / _S26;
}

float3 lutSample_0(float3 c_1, float n_1, KernelContext_0 thread* kernelContext_1)
{
    float _S27 = n_1 - 1.0f;
    float3 p_2 = clamp(c_1, float3(0.0f) , float3(1.0f) ) * float3(_S27) ;
    float _S28 = p_2.z;
    float b0_0 = floor(_S28);
    float _S29 = p_2.x + 0.5f;
    float _S30 = p_2.y + 0.5f;
    float _S31 = n_1 * n_1;
    return mix(((kernelContext_1->lut_texture_0).sample((kernelContext_1->lut_sampler_0), (float2((_S29 + b0_0 * n_1) / _S31, _S30 / n_1)), level((0.0f)))).xyz, ((kernelContext_1->lut_texture_0).sample((kernelContext_1->lut_sampler_0), (float2((_S29 + min(b0_0 + 1.0f, _S27) * n_1) / _S31, _S30 / n_1)), level((0.0f)))).xyz, float3((_S28 - b0_0)) );
}

float3 lutSample_1(float3 c_2, float n_2, KernelContext_0 thread* kernelContext_2)
{
    float _S32 = n_2 - 1.0f;
    float3 p_3 = clamp(c_2, float3(0.0f) , float3(1.0f) ) * float3(_S32) ;
    float _S33 = p_3.z;
    float b0_1 = floor(_S33);
    float _S34 = p_3.x + 0.5f;
    float _S35 = p_3.y + 0.5f;
    float _S36 = n_2 * n_2;
    return mix(((kernelContext_2->lut_texture_0).sample((kernelContext_2->lut_sampler_0), (float2((_S34 + b0_1 * n_2) / _S36, _S35 / n_2)), level((0.0f)))).xyz, ((kernelContext_2->lut_texture_0).sample((kernelContext_2->lut_sampler_0), (float2((_S34 + min(b0_1 + 1.0f, _S32) * n_2) / _S36, _S35 / n_2)), level((0.0f)))).xyz, float3((_S33 - b0_1)) );
}

float sdrLight_0(float v_4, int curve_4)
{
    bool extended_0;
    if(curve_4 == int(9))
    {
        extended_0 = true;
    }
    else
    {
        extended_0 = curve_4 == int(10);
    }
    bool _S37;
    if(curve_4 == int(0))
    {
        _S37 = true;
    }
    else
    {
        _S37 = curve_4 == int(6);
    }
    if(_S37)
    {
        _S37 = true;
    }
    else
    {
        if(extended_0)
        {
            _S37 = v_4 >= 0.0f;
        }
        else
        {
            _S37 = false;
        }
        if(_S37)
        {
            _S37 = v_4 <= 1.0f;
        }
        else
        {
            _S37 = false;
        }
    }
    if(_S37)
    {
        return pow(clamp(v_4, 0.0f, 1.0f), 2.4000000953674316f);
    }
    float _S38;
    if(extended_0)
    {
        _S38 = v_4;
    }
    else
    {
        _S38 = clamp(v_4, 0.0f, 1.0f);
    }
    return stepToLinear_0(_S38, curve_4);
}

float3 primariesTo709_0(float3 c_3, int primaries_0)
{
    if(primaries_0 == int(1))
    {
        return float3(dot(float3(1.6604909896850586f, -0.58764111995697021f, -0.072849899530410767f), c_3), dot(float3(-0.12455049902200699f, 1.1328998804092407f, -0.0083494000136852264f), c_3), dot(float3(-0.018150800839066505f, -0.10057889670133591f, 1.1187297105789185f), c_3));
    }
    else
    {
        if(primaries_0 == int(2))
        {
            return float3(dot(float3(1.2249401807785034f, -0.22494019567966461f, 0.0f), c_3), dot(float3(-0.04205700010061264f, 1.0420570373535156f, 0.0f), c_3), dot(float3(-0.019637599587440491f, -0.078635998070240021f, 1.0982736349105835f), c_3));
        }
        else
        {
            if(primaries_0 == int(3))
            {
                return float3(dot(float3(0.93954211473464966f, 0.050181400030851364f, 0.010276599787175655f), c_3), dot(float3(0.017772199586033821f, 0.96579289436340332f, 0.016434900462627411f), c_3), dot(float3(-0.0016216000076383352f, -0.0043696998618543148f, 1.0059913396835327f), c_3));
            }
            else
            {
                if(primaries_0 == int(4))
                {
                    return float3(dot(float3(1.0440431833267212f, -0.044043198227882385f, 0.0f), c_3), c_3.y, dot(float3(0.0f, 0.011793400160968304f, 0.98820662498474121f), c_3));
                }
                else
                {
                    if(primaries_0 == int(5))
                    {
                        return float3(dot(float3(1.4861568212509155f, -0.40355488657951355f, -0.082601942121982574f), c_3), dot(float3(-0.025101108476519585f, 0.95402467250823975f, 0.071076422929763794f), c_3), dot(float3(-0.027224002406001091f, -0.044095233082771301f, 1.0713192224502563f), c_3));
                    }
                    else
                    {
                        if(primaries_0 == int(6))
                        {
                            return float3(dot(float3(1.3461759090423584f, -0.33919507265090942f, -0.0069808443076908588f), c_3), dot(float3(-0.047351021319627762f, 1.0660514831542969f, -0.018700510263442993f), c_3), dot(float3(-0.021664982661604881f, -0.061313100159168243f, 1.0829781293869019f), c_3));
                        }
                        else
                        {
                            if(primaries_0 == int(7))
                            {
                                return float3(dot(float3(3.1466577053070068f, -1.6664638519287109f, -0.48019391298294067f), c_3), dot(float3(-0.99552160501480103f, 1.955756664276123f, 0.039764873683452606f), c_3), dot(float3(0.063594803214073181f, -0.21456322073936462f, 1.1509684324264526f), c_3));
                            }
                            else
                            {
                                if(primaries_0 == int(8))
                                {
                                    return float3(dot(float3(1.1575163602828979f, -0.15496237576007843f, -0.0025540280621498823f), c_3), dot(float3(-0.041500072926282883f, 1.0455678701400757f, -0.0040678516961634159f), c_3), dot(float3(-0.018050039187073708f, -0.078578270971775055f, 1.0966283082962036f), c_3));
                                }
                                else
                                {
                                    if(primaries_0 == int(9))
                                    {
                                        return float3(dot(float3(1.0252524614334106f, -0.026547534391283989f, 0.0012950750533491373f), c_3), dot(float3(0.019393507391214371f, 0.94802802801132202f, 0.0325784832239151f), c_3), dot(float3(-0.0017695316346362233f, -0.0014423226239159703f, 1.0032118558883667f), c_3));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    return c_3;
}

float eetf_0(float nits_1, float peak_0, float target_0)
{
    if(peak_0 <= target_0)
    {
        return min(nits_1, target_0);
    }
    float pqPeak_0 = nitsToPq_0(peak_0);
    float e1_0 = nitsToPq_0(nits_1) / pqPeak_0;
    float maxLum_0 = nitsToPq_0(target_0) / pqPeak_0;
    float ks_0 = 1.5f * maxLum_0 - 0.5f;
    float e2_0;
    if(e1_0 > ks_0)
    {
        float _S39 = 1.0f - ks_0;
        float t_1 = (e1_0 - ks_0) / _S39;
        float t2_0 = t_1 * t_1;
        float t3_0 = t2_0 * t_1;
        float _S40 = 3.0f * t2_0;
        e2_0 = (2.0f * t3_0 - _S40 + 1.0f) * ks_0 + (t3_0 - 2.0f * t2_0 + t_1) * _S39 + (-2.0f * t3_0 + _S40) * maxLum_0;
    }
    else
    {
        e2_0 = e1_0;
    }
    return pqToNits_0(min(e2_0, 1.0f) * pqPeak_0);
}

float3 displayLut_0(float3 encoded_0, float n_3, float headroom_0, KernelContext_0 thread* kernelContext_3)
{
    if(headroom_0 <= 1.0f)
    {
        float3 _S41 = lutSample_1(encoded_0, n_3, kernelContext_3);
        return _S41;
    }
    float3 _S42 = float3(headroom_0) ;
    float3 light_0 = float3(srgbDecode_0(encoded_0.x), srgbDecode_0(encoded_0.y), srgbDecode_0(encoded_0.z)) / _S42;
    float3 _S43 = lutSample_1(float3(srgbEncode_0(light_0.x), srgbEncode_0(light_0.y), srgbEncode_0(light_0.z)), n_3, kernelContext_3);
    float3 light_1 = float3(srgbDecode_0(_S43.x), srgbDecode_0(_S43.y), srgbDecode_0(_S43.z)) * _S42;
    return float3(srgbEncode_0(light_1.x), srgbEncode_0(light_1.y), srgbEncode_0(light_1.z));
}

struct pixelOutput_0
{
    float4 output_0 [[color(0)]];
};

struct pixelInput_0
{
    float2 q_1 [[user(TEXEL)]];
};

[[fragment]] pixelOutput_0 fs(pixelInput_0 _S44 [[stage_in]], float4 position_0 [[position]], Uniforms_0 constant* uniforms_1 [[buffer(0)]], texture2d<float, access::sample> plane0_texture_1 [[texture(0)]], sampler plane0_sampler_1 [[sampler(0)]], texture2d<float, access::sample> plane1_texture_1 [[texture(1)]], sampler plane1_sampler_1 [[sampler(1)]], texture2d<float, access::sample> plane2_texture_1 [[texture(2)]], sampler plane2_sampler_1 [[sampler(2)]], texture2d<float, access::sample> lut_texture_1 [[texture(3)]], sampler lut_sampler_1 [[sampler(3)]])
{
    thread KernelContext_0 kernelContext_4;
    (&kernelContext_4)->uniforms_0 = uniforms_1;
    (&kernelContext_4)->plane0_texture_0 = plane0_texture_1;
    (&kernelContext_4)->plane0_sampler_0 = plane0_sampler_1;
    (&kernelContext_4)->plane1_texture_0 = plane1_texture_1;
    (&kernelContext_4)->plane1_sampler_0 = plane1_sampler_1;
    (&kernelContext_4)->plane2_texture_0 = plane2_texture_1;
    (&kernelContext_4)->plane2_sampler_0 = plane2_sampler_1;
    (&kernelContext_4)->lut_texture_0 = lut_texture_1;
    (&kernelContext_4)->lut_sampler_0 = lut_sampler_1;
    int planesAndStage_0 = int(uniforms_1->chroma_0.z + 0.5f);
    int planes_0 = planesAndStage_0 & int(3);
    int lutStage_0 = (planesAndStage_0 >> 2U) & int(3);
    int step_1 = planesAndStage_0 >> 4U;
    int orientationAndSize_0 = int(uniforms_1->chroma_0.w + 0.5f);
    int orientation_0 = orientationAndSize_0 & int(7);
    float lutSize_0 = float(orientationAndSize_0 >> 3U);
    float2 uv_1 = uniforms_1->map_0.xy + unturn_0(_S44.q_1, orientation_0 & int(3), (orientation_0 & int(4)) != int(0)) * uniforms_1->map_0.zw;
    thread float3 ycbcr_1;
    bool _S45 = planes_0 == int(1);
    float alpha_0;
    if(_S45)
    {
        float4 _S46 = (((&kernelContext_4)->plane0_texture_0).sample(((&kernelContext_4)->plane0_sampler_0), (uv_1), level((0.0f))));
        ycbcr_1 = _S46.xyz;
        alpha_0 = _S46.w;
    }
    else
    {
        texture2d<float, access::sample> _S47 = (&kernelContext_4)->plane0_texture_0;
        thread uint w0_0;
        thread uint h0_0;
        (*((&w0_0)) = (_S47).get_width(0)),(*((&h0_0)) = (_S47).get_height(0));
        texture2d<float, access::sample> _S48 = (&kernelContext_4)->plane1_texture_0;
        thread uint w1_0;
        thread uint h1_0;
        (*((&w1_0)) = (_S48).get_width(0)),(*((&h1_0)) = (_S48).get_height(0));
        float2 lumaSize_0 = float2(float(w0_0), float(h0_0));
        float2 chromaSize_0 = float2(float(w1_0), float(h1_0));
        float2 cuv_0 = (uv_1 + uniforms_1->chroma_0.xy) * lumaSize_0 / (max(floor(lumaSize_0 / chromaSize_0 + float2(0.5f) ), float2(1.0f, 1.0f)) * chromaSize_0);
        ycbcr_1.x = (((&kernelContext_4)->plane0_texture_0).sample(((&kernelContext_4)->plane0_sampler_0), (uv_1), level((0.0f)))).x;
        if(planes_0 == int(2))
        {
            float4 _S49 = chromaSample_0((&kernelContext_4)->plane1_texture_0, (&kernelContext_4)->plane1_sampler_0, cuv_0);
            ycbcr_1.yz = _S49.xy;
        }
        else
        {
            float4 _S50 = chromaSample_0((&kernelContext_4)->plane1_texture_0, (&kernelContext_4)->plane1_sampler_0, cuv_0);
            ycbcr_1.y = _S50.x;
            float4 _S51 = chromaSample_0((&kernelContext_4)->plane2_texture_0, (&kernelContext_4)->plane2_sampler_0, cuv_0);
            ycbcr_1.z = _S51.x;
        }
        alpha_0 = 1.0f;
    }
    float3 rgb_0;
    if(step_1 == int(0))
    {
        rgb_0 = float3(dot((&kernelContext_4)->uniforms_0->rowR_0.xyz, ycbcr_1) + (&kernelContext_4)->uniforms_0->rowR_0.w, dot((&kernelContext_4)->uniforms_0->rowG_0.xyz, ycbcr_1) + (&kernelContext_4)->uniforms_0->rowG_0.w, dot((&kernelContext_4)->uniforms_0->rowB_0.xyz, ycbcr_1) + (&kernelContext_4)->uniforms_0->rowB_0.w);
    }
    else
    {
        if(_S45)
        {
            rgb_0 = ycbcr_1.yzx;
        }
        else
        {
            rgb_0 = ycbcr_1;
        }
        float3 _S52 = matrixStep_0(rgb_0, step_1, &kernelContext_4);
        rgb_0 = _S52;
    }
    if(lutStage_0 == int(1))
    {
        float3 _S53 = lutSample_0(rgb_0, lutSize_0, &kernelContext_4);
        rgb_0 = _S53;
    }
    int transfer_0 = int((&kernelContext_4)->uniforms_0->tone_0.x);
    bool hdrTarget_0 = ((&kernelContext_4)->uniforms_0->extra_0.y) > 0.5f;
    float white_0 = (&kernelContext_4)->uniforms_0->extra_0.x;
    float headroom_1;
    if(hdrTarget_0)
    {
        headroom_1 = (&kernelContext_4)->uniforms_0->tone_0.w / white_0;
    }
    else
    {
        headroom_1 = 1.0f;
    }
    float3 c_4;
    if(transfer_0 == int(0))
    {
        float3 c_5 = clamp(rgb_0, float3(0.0f) , float3(1.0f) );
        if(lutStage_0 == int(2))
        {
            float3 _S54 = lutSample_0(c_5, lutSize_0, &kernelContext_4);
            c_4 = _S54;
        }
        else
        {
            c_4 = c_5;
        }
        pixelOutput_0 _S55 = { float4(c_4, alpha_0) };
        return _S55;
    }
    bool _S56 = transfer_0 == int(1);
    bool sdr_0;
    if(_S56)
    {
        sdr_0 = true;
    }
    else
    {
        sdr_0 = transfer_0 >= int(5);
    }
    float3 light_2;
    int curve_5;
    if(sdr_0)
    {
        if(_S56)
        {
            curve_5 = int(0);
        }
        else
        {
            curve_5 = transfer_0 - int(1);
        }
        light_2 = float3(sdrLight_0(rgb_0.x, curve_5), sdrLight_0(rgb_0.y, curve_5), sdrLight_0(rgb_0.z, curve_5));
    }
    else
    {
        if(transfer_0 == int(2))
        {
            float3 c_6 = clamp(rgb_0, float3(0.0f) , float3(1.0f) );
            light_2 = float3(pqToNits_0(c_6.x), pqToNits_0(c_6.y), pqToNits_0(c_6.z)) / float3(white_0) ;
        }
        else
        {
            if(transfer_0 == int(3))
            {
                float lw_0 = (&kernelContext_4)->uniforms_0->extra_0.z;
                float3 c_7 = clamp(rgb_0, float3(0.0f) , float3(1.0f) );
                float3 scene_0 = float3(hlgToScene_0(c_7.x), hlgToScene_0(c_7.y), hlgToScene_0(c_7.z));
                light_2 = scene_0 * float3((lw_0 * pow(max(dot(float3(0.26269999146461487f, 0.67799997329711914f, 0.059300001710653305f), scene_0), 9.99999997475242708e-07f), 1.2000000476837158f + 0.41999998688697815f * log10(lw_0 / 1000.0f) - 1.0f)))  / float3(white_0) ;
            }
            else
            {
                light_2 = rgb_0 * float3((&kernelContext_4)->uniforms_0->extra_0.w) ;
            }
        }
    }
    float3 light_3 = primariesTo709_0(light_2, int((&kernelContext_4)->uniforms_0->tone_0.y));
    if(sdr_0)
    {
        float3 c_8 = clamp(light_3, float3(0.0f) , float3(1.0f) );
        if(_S56)
        {
            curve_5 = int(0);
        }
        else
        {
            curve_5 = transfer_0 - int(1);
        }
        if(curve_5 == int(0))
        {
            sdr_0 = true;
        }
        else
        {
            sdr_0 = curve_5 == int(6);
        }
        if(sdr_0)
        {
            sdr_0 = true;
        }
        else
        {
            sdr_0 = curve_5 == int(9);
        }
        if(sdr_0)
        {
            sdr_0 = true;
        }
        else
        {
            sdr_0 = curve_5 == int(10);
        }
        if(sdr_0)
        {
            c_4 = pow(c_8, float3(0.4166666567325592f) );
        }
        else
        {
            c_4 = float3(srgbEncode_0(c_8.x), srgbEncode_0(c_8.y), srgbEncode_0(c_8.z));
        }
        if(lutStage_0 == int(2))
        {
            float3 _S57 = lutSample_0(c_4, lutSize_0, &kernelContext_4);
            c_4 = _S57;
        }
        pixelOutput_0 _S58 = { float4(c_4, alpha_0) };
        return _S58;
    }
    float peak_1 = (&kernelContext_4)->uniforms_0->tone_0.z;
    float target_1 = (&kernelContext_4)->uniforms_0->tone_0.w;
    float3 _S59 = float3(0.0f) ;
    float3 _S60 = max(light_3, _S59);
    float m_0 = max(_S60.x, max(_S60.y, _S60.z)) * white_0;
    if(m_0 > 0.0f)
    {
        sdr_0 = peak_1 > target_1;
    }
    else
    {
        sdr_0 = false;
    }
    if(sdr_0)
    {
        c_4 = _S60 * float3((eetf_0(m_0, peak_1, target_1) / m_0)) ;
    }
    else
    {
        c_4 = min(_S60, float3((target_1 / white_0)) );
    }
    float3 encoded_1 = float3(srgbEncode_0(c_4.x), srgbEncode_0(c_4.y), srgbEncode_0(c_4.z));
    float3 encoded_2;
    if(!hdrTarget_0)
    {
        encoded_2 = clamp(encoded_1, _S59, float3(1.0f) );
    }
    else
    {
        encoded_2 = encoded_1;
    }
    if(lutStage_0 == int(2))
    {
        float3 _S61 = displayLut_0(encoded_2, lutSize_0, headroom_1, &kernelContext_4);
        encoded_2 = _S61;
    }
    pixelOutput_0 _S62 = { float4(encoded_2, alpha_0) };
    return _S62;
}

