#version 300 es
precision mediump float;
precision highp int;

layout(std140) uniform Uniforms_std430
{
    highp vec4 toClip;
    highp vec4 map;
    highp vec4 rowR;
    highp vec4 rowG;
    highp vec4 rowB;
    highp vec4 chroma;
    highp vec4 tone;
    highp vec4 extra;
} uniforms;

uniform highp sampler2D kz_texture0;
uniform highp sampler2D kz_texture1;
uniform highp sampler2D kz_texture2;
uniform highp sampler2D kz_texture3;

in highp vec2 kz_v0;
layout(location = 0) out highp vec4 entryPointParam_fs;

highp vec2 unturn(highp vec2 q, int turns, bool mirrored)
{
    highp vec2 s = q;
    if (turns == 1)
    {
        s = vec2(q.y, 1.0 - q.x);
    }
    else
    {
        if (turns == 2)
        {
            s = vec2(1.0 - q.x, 1.0 - q.y);
        }
        else
        {
            if (turns == 3)
            {
                s = vec2(1.0 - q.y, q.x);
            }
        }
    }
    if (mirrored)
    {
        s.x = 1.0 - s.x;
    }
    return s;
}

highp vec4 planeLoad(ivec2 _296)
{
    highp vec4 _304 = texelFetch(kz_texture1, ivec3(_296, 0).xy, 0);
    return _304;
}

highp vec4 chromaSample(highp vec2 _258)
{
    uvec2 _vecSize = uvec2(textureSize(kz_texture1, 0));
    uint w = _vecSize.x;
    uint h = _vecSize.y;
    highp vec2 last = vec2(float(w) - 1.0, float(h) - 1.0);
    highp vec2 _283 = clamp((_258 * vec2(float(w), float(h))) - vec2(0.5), vec2(0.0), last);
    highp vec2 _285 = floor(_283);
    ivec2 _287 = ivec2(_285);
    ivec2 _291 = ivec2(min(_285 + vec2(1.0), last));
    highp vec2 f = _283 - _285;
    highp vec4 _293 = planeLoad(_287);
    highp vec4 _313 = planeLoad(ivec2(_287.x, _291.y));
    highp float _316 = f.x;
    highp vec4 top = _293 + ((planeLoad(ivec2(_291.x, _287.y)) - _293) * _316);
    return top + (((_313 + ((planeLoad(_291) - _313) * _316)) - top) * f.y);
}

highp vec4 planeLoad_1(ivec2 _378)
{
    highp vec4 _385 = texelFetch(kz_texture2, ivec3(_378, 0).xy, 0);
    return _385;
}

highp vec4 chromaSample_1(highp vec2 _341)
{
    uvec2 _vecSize = uvec2(textureSize(kz_texture2, 0));
    uint w = _vecSize.x;
    uint h = _vecSize.y;
    highp vec2 last = vec2(float(w) - 1.0, float(h) - 1.0);
    highp vec2 _367 = clamp((_341 * vec2(float(w), float(h))) - vec2(0.5), vec2(0.0), last);
    highp vec2 _369 = floor(_367);
    ivec2 _370 = ivec2(_369);
    ivec2 _374 = ivec2(min(_369 + vec2(1.0), last));
    highp vec2 f = _367 - _369;
    highp vec4 _376 = planeLoad_1(_370);
    highp vec4 _394 = planeLoad_1(ivec2(_370.x, _374.y));
    highp float _397 = f.x;
    highp vec4 top = _376 + ((planeLoad_1(ivec2(_374.x, _370.y)) - _376) * _397);
    return top + (((_394 + ((planeLoad_1(_374) - _394) * _397)) - top) * f.y);
}

highp float bt709ToLinear(highp float v)
{
    highp float _601 = max(v, 0.0);
    highp float _597;
    if (_601 < 0.0810000002384185791015625)
    {
        _597 = _601 / 4.5;
    }
    else
    {
        _597 = pow((_601 + 0.098999999463558197021484375) / 1.09899997711181640625, 2.22222232818603515625);
    }
    return _597;
}

highp float pqToNits(highp float e)
{
    highp float _627 = pow(clamp(e, 0.0, 1.0), 0.0126833133399486541748046875);
    return 10000.0 * pow(max(_627 - 0.8359375, 0.0) / (18.8515625 - (18.6875 * _627)), 6.277394771575927734375);
}

highp float hlgToScene(highp float e)
{
    highp float _654 = max(e, 0.0);
    highp float _650;
    if (_654 <= 0.5)
    {
        _650 = (_654 * _654) / 3.0;
    }
    else
    {
        _650 = (exp((_654 - 0.559910714626312255859375) / 0.1788327693939208984375) + 0.28466892242431640625) / 12.0;
    }
    return _650;
}

highp float srgbDecode(highp float e)
{
    highp float _769 = abs(e);
    highp float v;
    if (_769 <= 0.040449999272823333740234375)
    {
        v = _769 / 12.9200000762939453125;
    }
    else
    {
        v = pow((_769 + 0.054999999701976776123046875) / 1.05499994754791259765625, 2.400000095367431640625);
    }
    if (e < 0.0)
    {
        v = -v;
    }
    return v;
}

highp float stepToLinear(highp float v, int curve)
{
    if (curve == 0)
    {
        return bt709ToLinear(v);
    }
    else
    {
        if (curve == 1)
        {
            return pqToNits(v) / 10000.0;
        }
        else
        {
            if (curve == 2)
            {
                return hlgToScene(v);
            }
            else
            {
                if (curve == 4)
                {
                    return pow(max(v, 0.0), 2.2000000476837158203125);
                }
                else
                {
                    if (curve == 5)
                    {
                        return pow(max(v, 0.0), 2.7999999523162841796875);
                    }
                    else
                    {
                        highp float _545;
                        if (curve == 6)
                        {
                            if (v < 0.091300003230571746826171875)
                            {
                                _545 = v / 4.0;
                            }
                            else
                            {
                                _545 = pow((v + 0.111500002443790435791015625) / 1.1115000247955322265625, 2.22222232818603515625);
                            }
                            return _545;
                        }
                        else
                        {
                            if (curve == 7)
                            {
                                return pow(10.0, 2.0 * (max(v, 0.0) - 1.0));
                            }
                            else
                            {
                                if (curve == 8)
                                {
                                    return pow(10.0, 2.5 * (max(v, 0.0) - 1.0));
                                }
                                else
                                {
                                    if (curve == 9)
                                    {
                                        if (v < 0.0)
                                        {
                                            _545 = -bt709ToLinear(-v);
                                        }
                                        else
                                        {
                                            _545 = bt709ToLinear(v);
                                        }
                                        return _545;
                                    }
                                    else
                                    {
                                        if (curve == 10)
                                        {
                                            if (v < 0.0)
                                            {
                                                _545 = (-bt709ToLinear((-4.0) * v)) / 4.0;
                                            }
                                            else
                                            {
                                                _545 = bt709ToLinear(v);
                                            }
                                            return _545;
                                        }
                                        else
                                        {
                                            if (curve == 11)
                                            {
                                                return srgbDecode(v);
                                            }
                                            else
                                            {
                                                if (curve == 12)
                                                {
                                                    return 1.09104168415069580078125 * pow(max(v, 0.0), 2.599999904632568359375);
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
    return v;
}

highp float bt709FromLinear(highp float l)
{
    highp float _884 = max(l, 0.0);
    highp float _880;
    if (_884 < 0.017999999225139617919921875)
    {
        _880 = _884 * 4.5;
    }
    else
    {
        _880 = (1.09899997711181640625 * pow(_884, 0.449999988079071044921875)) - 0.098999999463558197021484375;
    }
    return _880;
}

highp float nitsToPq(highp float nits)
{
    highp float _909 = pow(clamp(nits / 10000.0, 0.0, 1.0), 0.1593017578125);
    return pow((0.8359375 + (18.8515625 * _909)) / (1.0 + (18.6875 * _909)), 78.84375);
}

highp float sceneToHlg(highp float l)
{
    highp float _930 = max(l, 0.0);
    highp float _926;
    if (_930 <= 0.083333335816860198974609375)
    {
        _926 = sqrt(3.0 * _930);
    }
    else
    {
        _926 = min((0.1788327693939208984375 * log((12.0 * _930) - 0.28466892242431640625)) + 0.559910714626312255859375, 1.0);
    }
    return _926;
}

highp float srgbEncode(highp float v)
{
    highp float _1038 = abs(v);
    highp float e;
    if (_1038 <= 0.003130800090730190277099609375)
    {
        e = _1038 * 12.9200000762939453125;
    }
    else
    {
        e = (1.05499994754791259765625 * pow(_1038, 0.4166666567325592041015625)) - 0.054999999701976776123046875;
    }
    if (v < 0.0)
    {
        e = -e;
    }
    return e;
}

highp float stepFromLinear(highp float l, int curve)
{
    if (curve == 0)
    {
        return bt709FromLinear(l);
    }
    else
    {
        if (curve == 1)
        {
            return nitsToPq(l * 10000.0);
        }
        else
        {
            if (curve == 2)
            {
                return sceneToHlg(l);
            }
            else
            {
                if (curve == 4)
                {
                    return pow(max(l, 0.0), 0.454545438289642333984375);
                }
                else
                {
                    if (curve == 5)
                    {
                        return pow(max(l, 0.0), 0.357142865657806396484375);
                    }
                    else
                    {
                        highp float _829;
                        if (curve == 6)
                        {
                            if (l < 0.02280000038444995880126953125)
                            {
                                _829 = l * 4.0;
                            }
                            else
                            {
                                _829 = (1.1115000247955322265625 * pow(l, 0.449999988079071044921875)) - 0.111500002443790435791015625;
                            }
                            return _829;
                        }
                        else
                        {
                            if (curve == 7)
                            {
                                return max(1.0 + ((log(max(l, 0.00999999977648258209228515625)) * 0.4342944920063018798828125) / 2.0), 0.0);
                            }
                            else
                            {
                                if (curve == 8)
                                {
                                    return max(1.0 + ((log(max(l, 0.00316227762959897518157958984375)) * 0.4342944920063018798828125) / 2.5), 0.0);
                                }
                                else
                                {
                                    if (curve == 9)
                                    {
                                        if (l < 0.0)
                                        {
                                            _829 = -bt709FromLinear(-l);
                                        }
                                        else
                                        {
                                            _829 = bt709FromLinear(l);
                                        }
                                        return _829;
                                    }
                                    else
                                    {
                                        if (curve == 10)
                                        {
                                            if (l < 0.0)
                                            {
                                                _829 = (-bt709FromLinear((-4.0) * l)) / 4.0;
                                            }
                                            else
                                            {
                                                _829 = bt709FromLinear(l);
                                            }
                                            return _829;
                                        }
                                        else
                                        {
                                            if (curve == 11)
                                            {
                                                return srgbEncode(l);
                                            }
                                            else
                                            {
                                                if (curve == 12)
                                                {
                                                    return pow((max(l, 0.0) * 48.0) / 52.369998931884765625, 0.3846153914928436279296875);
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
    return l;
}

highp vec3 matrixStep(highp vec3 ycbcr, int _step)
{
    highp float _484 = (uniforms.rowR.x * ycbcr.x) + uniforms.rowR.w;
    highp float _492 = (uniforms.rowG.y * ycbcr.y) + uniforms.rowG.w;
    highp float _500 = (uniforms.rowB.z * ycbcr.z) + uniforms.rowB.w;
    highp vec3 n = vec3(_484, _492, _500);
    if (_step <= 13)
    {
        int curve_1 = _step - 1;
        highp float _457;
        if (_492 < 0.0)
        {
            _457 = uniforms.rowG.x;
        }
        else
        {
            _457 = uniforms.rowG.z;
        }
        highp float _522 = _457;
        highp float b = _484 + ((_492 * 2.0) * _522);
        if (_500 < 0.0)
        {
            _457 = uniforms.rowB.x;
        }
        else
        {
            _457 = uniforms.rowB.y;
        }
        highp float r = _484 + ((_500 * 2.0) * _457);
        return vec3(r, stepFromLinear(((stepToLinear(_484, curve_1) - (uniforms.rowR.y * stepToLinear(r, curve_1))) - (uniforms.rowR.z * stepToLinear(b, curve_1))) / ((1.0 - uniforms.rowR.y) - uniforms.rowR.z), curve_1), b);
    }
    else
    {
        if (_step <= 15)
        {
            bool hlg = _step == 15;
            int curve;
            if (hlg)
            {
                curve = 2;
            }
            else
            {
                curve = 1;
            }
            highp vec3 lmsE;
            if (hlg)
            {
                lmsE = vec3(dot(vec3(1.0, 0.01571857929229736328125, 0.20958106219768524169921875), n), dot(vec3(1.0, -0.01571857929229736328125, -0.20958106219768524169921875), n), dot(vec3(1.0, 1.02127110958099365234375, -0.605274498462677001953125), n));
            }
            else
            {
                lmsE = vec3(dot(vec3(1.0, 0.008609036915004253387451171875, 0.11102962493896484375), n), dot(vec3(1.0, -0.008609036915004253387451171875, -0.11102962493896484375), n), dot(vec3(1.0, 0.560031354427337646484375, -0.3206271827220916748046875), n));
            }
            highp vec3 lms = vec3(stepToLinear(lmsE.x, curve), stepToLinear(lmsE.y, curve), stepToLinear(lmsE.z, curve));
            return vec3(stepFromLinear(dot(vec3(3.4366066455841064453125, -2.506452083587646484375, 0.06984542310237884521484375), lms), curve), stepFromLinear(dot(vec3(-0.791329562664031982421875, 1.98360049724578857421875, -0.19227088987827301025390625), lms), curve), stepFromLinear(dot(vec3(-0.0259498991072177886962890625, -0.09891371428966522216796875, 1.12486362457275390625), lms), curve));
        }
    }
    highp vec3 _1163 = round(n);
    highp float _1165 = _1163.y;
    highp float t = _1163.x - floor(_1165 * 0.5);
    highp float _1170 = _1163.z;
    highp float b_1 = t - floor(_1170 * 0.5);
    return clamp(vec3(b_1 + _1170, t + _1165, b_1), vec3(0.0), vec3(uniforms.rowR.y)) / vec3(uniforms.rowR.y);
}

highp vec3 lutSample(highp vec3 c, highp float n)
{
    highp float _1196 = n - 1.0;
    highp vec3 p = clamp(c, vec3(0.0), vec3(1.0)) * _1196;
    highp float _1198 = p.z;
    highp float _1199 = floor(_1198);
    highp float _1203 = p.x + 0.5;
    highp float _1205 = p.y + 0.5;
    highp float _1208 = n * n;
    highp vec4 _1215 = textureLod(kz_texture3, vec2((_1203 + (_1199 * n)) / _1208, _1205 / n), 0.0);
    highp vec4 _1224 = textureLod(kz_texture3, vec2((_1203 + (min(_1199 + 1.0, _1196) * n)) / _1208, _1205 / n), 0.0);
    return mix(_1215.xyz, _1224.xyz, vec3(_1198 - _1199));
}

highp float sdrLight(highp float v, int curve)
{
    bool extended;
    if (curve == 9)
    {
        extended = true;
    }
    else
    {
        extended = curve == 10;
    }
    bool _1295;
    if (curve == 0)
    {
        _1295 = true;
    }
    else
    {
        _1295 = curve == 6;
    }
    if (_1295)
    {
        _1295 = true;
    }
    else
    {
        if (extended)
        {
            _1295 = v >= 0.0;
        }
        else
        {
            _1295 = false;
        }
        if (_1295)
        {
            _1295 = v <= 1.0;
        }
        else
        {
            _1295 = false;
        }
    }
    if (_1295)
    {
        return pow(clamp(v, 0.0, 1.0), 2.400000095367431640625);
    }
    highp float _1296;
    if (extended)
    {
        _1296 = v;
    }
    else
    {
        _1296 = clamp(v, 0.0, 1.0);
    }
    return stepToLinear(_1296, curve);
}

highp vec3 primariesTo709(highp vec3 c, int primaries)
{
    if (primaries == 1)
    {
        return vec3(dot(vec3(1.66049098968505859375, -0.58764111995697021484375, -0.0728498995304107666015625), c), dot(vec3(-0.124550499022006988525390625, 1.13289988040924072265625, -0.0083494000136852264404296875), c), dot(vec3(-0.01815080083906650543212890625, -0.100578896701335906982421875, 1.11872971057891845703125), c));
    }
    else
    {
        if (primaries == 2)
        {
            return vec3(dot(vec3(1.22494018077850341796875, -0.22494019567966461181640625, 0.0), c), dot(vec3(-0.042057000100612640380859375, 1.042057037353515625, 0.0), c), dot(vec3(-0.01963759958744049072265625, -0.078635998070240020751953125, 1.09827363491058349609375), c));
        }
        else
        {
            if (primaries == 3)
            {
                return vec3(dot(vec3(0.939542114734649658203125, 0.0501814000308513641357421875, 0.010276599787175655364990234375), c), dot(vec3(0.01777219958603382110595703125, 0.9657928943634033203125, 0.016434900462627410888671875), c), dot(vec3(-0.00162160000763833522796630859375, -0.0043696998618543148040771484375, 1.00599133968353271484375), c));
            }
            else
            {
                if (primaries == 4)
                {
                    return vec3(dot(vec3(1.04404318332672119140625, -0.04404319822788238525390625, 0.0), c), c.y, dot(vec3(0.0, 0.011793400160968303680419921875, 0.9882066249847412109375), c));
                }
                else
                {
                    if (primaries == 5)
                    {
                        return vec3(dot(vec3(1.48615682125091552734375, -0.4035548865795135498046875, -0.082601942121982574462890625), c), dot(vec3(-0.02510110847651958465576171875, 0.95402467250823974609375, 0.0710764229297637939453125), c), dot(vec3(-0.02722400240600109100341796875, -0.04409523308277130126953125, 1.07131922245025634765625), c));
                    }
                    else
                    {
                        if (primaries == 6)
                        {
                            return vec3(dot(vec3(1.3461759090423583984375, -0.339195072650909423828125, -0.0069808443076908588409423828125), c), dot(vec3(-0.0473510213196277618408203125, 1.066051483154296875, -0.0187005102634429931640625), c), dot(vec3(-0.02166498266160488128662109375, -0.061313100159168243408203125, 1.08297812938690185546875), c));
                        }
                        else
                        {
                            if (primaries == 7)
                            {
                                return vec3(dot(vec3(3.1466577053070068359375, -1.6664638519287109375, -0.480193912982940673828125), c), dot(vec3(-0.995521605014801025390625, 1.955756664276123046875, 0.039764873683452606201171875), c), dot(vec3(0.06359480321407318115234375, -0.2145632207393646240234375, 1.15096843242645263671875), c));
                            }
                            else
                            {
                                if (primaries == 8)
                                {
                                    return vec3(dot(vec3(1.15751636028289794921875, -0.15496237576007843017578125, -0.00255402806214988231658935546875), c), dot(vec3(-0.0415000729262828826904296875, 1.04556787014007568359375, -0.0040678516961634159088134765625), c), dot(vec3(-0.01805003918707370758056640625, -0.078578270971775054931640625, 1.09662830829620361328125), c));
                                }
                                else
                                {
                                    if (primaries == 9)
                                    {
                                        return vec3(dot(vec3(1.02525246143341064453125, -0.02654753439128398895263671875, 0.00129507505334913730621337890625), c), dot(vec3(0.0193935073912143707275390625, 0.948028028011322021484375, 0.03257848322391510009765625), c), dot(vec3(-0.001769531634636223316192626953125, -0.001442322623915970325469970703125, 1.00321185588836669921875), c));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    return c;
}

highp float eetf(highp float nits, highp float peak, highp float target)
{
    if (peak <= target)
    {
        return min(nits, target);
    }
    highp float pqPeak = nitsToPq(peak);
    highp float e1 = nitsToPq(nits) / pqPeak;
    highp float maxLum = nitsToPq(target) / pqPeak;
    highp float ks = (1.5 * maxLum) - 0.5;
    highp float e2;
    if (e1 > ks)
    {
        highp float _1758 = 1.0 - ks;
        highp float t = (e1 - ks) / _1758;
        highp float t2 = t * t;
        highp float t3 = t2 * t;
        highp float _1763 = 3.0 * t2;
        e2 = (((((2.0 * t3) - _1763) + 1.0) * ks) + (((t3 - (2.0 * t2)) + t) * _1758)) + ((((-2.0) * t3) + _1763) * maxLum);
    }
    else
    {
        e2 = e1;
    }
    return pqToNits(min(e2, 1.0) * pqPeak);
}

highp vec3 displayLut(highp vec3 encoded, highp float n, highp float headroom)
{
    if (headroom <= 1.0)
    {
        return lutSample(encoded, n);
    }
    highp vec3 light = vec3(srgbDecode(encoded.x), srgbDecode(encoded.y), srgbDecode(encoded.z)) / vec3(headroom);
    highp vec3 e = lutSample(vec3(srgbEncode(light.x), srgbEncode(light.y), srgbEncode(light.z)), n);
    highp vec3 light_1 = vec3(srgbDecode(e.x), srgbDecode(e.y), srgbDecode(e.z)) * headroom;
    return vec3(srgbEncode(light_1.x), srgbEncode(light_1.y), srgbEncode(light_1.z));
}

void main()
{
    int planesAndStage = int(uniforms.chroma.z + 0.5);
    int planes = planesAndStage & 3;
    int lutStage = (planesAndStage >> 2) & 3;
    int step = planesAndStage >> 4;
    int orientationAndSize = int(uniforms.chroma.w + 0.5);
    int orientation = orientationAndSize & 7;
    highp float lutSize = float(orientationAndSize >> 3);
    highp vec2 uv = uniforms.map.xy + (unturn(kz_v0, orientation & 3, (orientation & 4) != 0) * uniforms.map.zw);
    bool _195 = planes == 1;
    highp vec3 ycbcr;
    highp float alpha;
    if (_195)
    {
        highp vec4 _204 = textureLod(kz_texture0, uv, 0.0);
        ycbcr = _204.xyz;
        alpha = _204.w;
    }
    else
    {
        uvec2 _vecSize = uvec2(textureSize(kz_texture0, 0));
        uint w0 = _vecSize.x;
        uint h0 = _vecSize.y;
        uvec2 _vecSize_1 = uvec2(textureSize(kz_texture1, 0));
        uint w1 = _vecSize_1.x;
        uint h1 = _vecSize_1.y;
        highp vec2 lumaSize = vec2(float(w0), float(h0));
        highp vec2 chromaSize = vec2(float(w1), float(h1));
        highp vec2 cuv = ((uv + uniforms.chroma.xy) * lumaSize) / (max(floor((lumaSize / chromaSize) + vec2(0.5)), vec2(1.0)) * chromaSize);
        highp vec4 _250 = textureLod(kz_texture0, uv, 0.0);
        ycbcr.x = _250.x;
        if (planes == 2)
        {
            highp vec2 _327 = chromaSample(cuv).xy;
            ycbcr.y = _327.x;
            ycbcr.z = _327.y;
        }
        else
        {
            ycbcr.y = chromaSample(cuv).x;
            ycbcr.z = chromaSample_1(cuv).x;
        }
        alpha = 1.0;
    }
    highp vec3 rgb;
    if (step == 0)
    {
        rgb = vec3(dot(uniforms.rowR.xyz, ycbcr) + uniforms.rowR.w, dot(uniforms.rowG.xyz, ycbcr) + uniforms.rowG.w, dot(uniforms.rowB.xyz, ycbcr) + uniforms.rowB.w);
    }
    else
    {
        if (_195)
        {
            rgb = ycbcr.yzx;
        }
        else
        {
            rgb = ycbcr;
        }
        rgb = matrixStep(rgb, step);
    }
    if (lutStage == 1)
    {
        rgb = lutSample(rgb, lutSize);
    }
    int transfer = int(uniforms.tone.x);
    bool hdrTarget = uniforms.extra.y > 0.5;
    highp float headroom;
    if (hdrTarget)
    {
        headroom = uniforms.tone.w / uniforms.extra.x;
    }
    else
    {
        headroom = 1.0;
    }
    highp vec3 positive;
    if (transfer == 0)
    {
        highp vec3 _1253 = clamp(rgb, vec3(0.0), vec3(1.0));
        if (lutStage == 2)
        {
            positive = lutSample(_1253, lutSize);
        }
        else
        {
            positive = _1253;
        }
        entryPointParam_fs = vec4(positive, alpha);
        return;
    }
    bool _1270 = transfer == 1;
    bool sdr;
    if (_1270)
    {
        sdr = true;
    }
    else
    {
        sdr = transfer >= 5;
    }
    highp vec3 light;
    int curve;
    if (sdr)
    {
        if (_1270)
        {
            curve = 0;
        }
        else
        {
            curve = transfer - 1;
        }
        light = vec3(sdrLight(rgb.x, curve), sdrLight(rgb.y, curve), sdrLight(rgb.z, curve));
    }
    else
    {
        if (transfer == 2)
        {
            highp vec3 _1380 = clamp(rgb, vec3(0.0), vec3(1.0));
            light = vec3(pqToNits(_1380.x), pqToNits(_1380.y), pqToNits(_1380.z)) / vec3(uniforms.extra.x);
        }
        else
        {
            if (transfer == 3)
            {
                highp vec3 _1399 = clamp(rgb, vec3(0.0), vec3(1.0));
                highp vec3 scene = vec3(hlgToScene(_1399.x), hlgToScene(_1399.y), hlgToScene(_1399.z));
                light = (scene * (uniforms.extra.z * pow(max(dot(vec3(0.2626999914646148681640625, 0.677999973297119140625, 0.0593000017106533050537109375), scene), 9.9999999747524270787835121154785e-07), (1.2000000476837158203125 + (0.4199999868869781494140625 * (log(uniforms.extra.z / 1000.0) * 0.4342944920063018798828125))) - 1.0))) / vec3(uniforms.extra.x);
            }
            else
            {
                light = rgb * uniforms.extra.w;
            }
        }
    }
    highp vec3 light_1 = primariesTo709(light, int(uniforms.tone.y));
    if (sdr)
    {
        highp vec3 _1649 = clamp(light_1, vec3(0.0), vec3(1.0));
        if (_1270)
        {
            curve = 0;
        }
        else
        {
            curve = transfer - 1;
        }
        if (curve == 0)
        {
            sdr = true;
        }
        else
        {
            sdr = curve == 6;
        }
        if (sdr)
        {
            sdr = true;
        }
        else
        {
            sdr = curve == 9;
        }
        if (sdr)
        {
            sdr = true;
        }
        else
        {
            sdr = curve == 10;
        }
        if (sdr)
        {
            positive = pow(_1649, vec3(0.4166666567325592041015625));
        }
        else
        {
            positive = vec3(srgbEncode(_1649.x), srgbEncode(_1649.y), srgbEncode(_1649.z));
        }
        if (lutStage == 2)
        {
            positive = lutSample(positive, lutSize);
        }
        entryPointParam_fs = vec4(positive, alpha);
        return;
    }
    highp vec3 _1713 = max(light_1, vec3(0.0));
    highp float m = max(_1713.x, max(_1713.y, _1713.z)) * uniforms.extra.x;
    if (m > 0.0)
    {
        sdr = uniforms.tone.z > uniforms.tone.w;
    }
    else
    {
        sdr = false;
    }
    if (sdr)
    {
        positive = _1713 * (eetf(m, uniforms.tone.z, uniforms.tone.w) / m);
    }
    else
    {
        positive = min(_1713, vec3(uniforms.tone.w / uniforms.extra.x));
    }
    highp vec3 encoded_1 = vec3(srgbEncode(positive.x), srgbEncode(positive.y), srgbEncode(positive.z));
    highp vec3 encoded;
    if (!hdrTarget)
    {
        encoded = clamp(encoded_1, vec3(0.0), vec3(1.0));
    }
    else
    {
        encoded = encoded_1;
    }
    if (lutStage == 2)
    {
        encoded = displayLut(encoded, lutSize, headroom);
    }
    entryPointParam_fs = vec4(encoded, alpha);
}

