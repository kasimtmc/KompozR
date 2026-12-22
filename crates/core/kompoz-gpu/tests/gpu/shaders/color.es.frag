#version 300 es
// The device tests' color on OpenGL ES 3 / WebGL 2 (color.frag's): each instance's, with red and blue swapped where
// the specialization constant says (as the generated shaders have them: a macro the pipeline defines).
precision highp float;

#ifndef SPIRV_CROSS_CONSTANT_ID_0
#define SPIRV_CROSS_CONSTANT_ID_0 0
#endif
const int SWAP_RED_AND_BLUE = SPIRV_CROSS_CONSTANT_ID_0;

in vec4 kz_v0;
layout(location = 0) out vec4 outColor;

void main() {
    outColor = SWAP_RED_AND_BLUE == 1 ? kz_v0.bgra : kz_v0;
}
