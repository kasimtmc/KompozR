#version 300 es
// The device tests' vertex shader on OpenGL ES 3 / WebGL 2 (quad.vert's, bound as kompoz-gpu-gles binds the
// generated shaders: the uniforms the one uniform block, the varyings kz_v<location>): each instance a rectangle
// (left, top, right, bottom in px) and a color (premultiplied), drawn as two triangles made from the vertex index;
// the texture coordinates go over the source rectangle in the uniforms. Compiled at run time.

layout(location = 0) in vec4 rect;
layout(location = 1) in vec4 color;

layout(std140) uniform Uniforms {
    vec4 toClip;  // px to clip space: x * toClip.xy + toClip.zw
    vec4 source;  // the texture coordinates at the rectangle's corners: left, top, right, bottom
} u;

out vec4 kz_v0;
out vec2 kz_v1;

const vec2 corners[6] = vec2[](vec2(0, 0), vec2(1, 0), vec2(0, 1), vec2(1, 0), vec2(1, 1), vec2(0, 1));

void main() {
    vec2 corner = corners[gl_VertexID];
    vec2 p = mix(rect.xy, rect.zw, corner);
    gl_Position = vec4(p * u.toClip.xy + u.toClip.zw, 0, 1);
    kz_v0 = color;
    kz_v1 = mix(u.source.xy, u.source.zw, corner);
}
