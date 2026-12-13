#version 460

layout (location = 0) in vec2 inUV;
layout (location = 1) in vec4 inColor;

layout (location = 0) out vec4 outColor;

layout (binding = 0) uniform sampler2D sprite;

void main()
{
    vec4 texel = texture(sprite, inUV);
    outColor = vec4(texel.rgb * inColor.rgb, texel.a * inColor.a);
}
