#version 300 es
// The device tests' texture on OpenGL ES 3 / WebGL 2 (texture.frag's): slot 0's texel at the texture coordinates,
// times the instance's alpha.
precision highp float;

uniform highp sampler2D kz_texture0;

in vec4 kz_v0;
in vec2 kz_v1;
layout(location = 0) out vec4 outColor;

void main() {
    outColor = texture(kz_texture0, kz_v1) * kz_v0.a;
}
