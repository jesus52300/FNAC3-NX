#version 460

layout (location = 0) in vec2 inUV;
layout (location = 1) in vec4 inColor;
layout (location = 2) in float inEffect;
layout (location = 3) in vec4 inParams;

layout (location = 0) out vec4 outColor;

layout (binding = 0) uniform sampler2D sprite;
layout (binding = 1) uniform sampler2D keyTex;

void main()
{
    vec4 texel = texture(sprite, inUV);
    vec3 rgb = texel.rgb;
    int effect = int(inEffect + 0.5);
    if (effect == 1) {
        // SimpleMask.fx: rgb = rgb + (fC - rgb) * fFade.
        rgb = rgb + (inParams.rgb - rgb) * inParams.a;
    } else if (effect == 2) {
        // PixelScrambleRev.fx: per channel Out - Key, wrapped below zero by
        // 1.0 + 1/255 like the original shader.
        vec3 k = texture(keyTex, inUV).rgb;
        vec3 d = rgb - k;
        float wrap = 1.0 + 1.0 / 255.0;
        if (d.r < 0.0) d.r += wrap;
        if (d.g < 0.0) d.g += wrap;
        if (d.b < 0.0) d.b += wrap;
        rgb = d;
    } else if (effect == 3) {
        // FlipX.fx: mirror the texture horizontally.
        rgb = texture(sprite, vec2(1.0 - inUV.x, inUV.y)).rgb;
    }
    outColor = vec4(rgb * inColor.rgb, texel.a * inColor.a);
}
