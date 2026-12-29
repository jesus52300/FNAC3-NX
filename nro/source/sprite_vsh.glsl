#version 460

layout (location = 0) in vec2 inPos;
layout (location = 1) in vec2 inUV;
layout (location = 2) in vec4 inColor;
layout (location = 3) in float inEffect;
layout (location = 4) in vec4 inParams;

layout (location = 0) out vec2 outUV;
layout (location = 1) out vec4 outColor;
layout (location = 2) out float outEffect;
layout (location = 3) flat out vec4 outParams;

void main()
{
    gl_Position = vec4(inPos, 0.0, 1.0);
    outUV = inUV;
    outColor = inColor;
    outEffect = inEffect;
    outParams = inParams;
}
