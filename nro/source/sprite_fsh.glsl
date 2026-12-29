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
    float alpha = texel.a;
    int code = int(inEffect + 0.5);
    int effect = code & 7;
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
        // DirBlur: seven samples along a line.
        vec4 sum = texel;
        for (int i = 1; i <= 3; i++) {
            vec2 step = inParams.xy * (float(i) / 3.0);
            sum += texture(sprite, inUV + step) + texture(sprite, inUV - step);
        }
        rgb = sum.rgb / 7.0;
        alpha = sum.a / 7.0;
    } else if (effect == 4) {
        // The flashlight in the darkness of the night.
        rgb *= 1.0 - texture(keyTex, inUV * inParams.xy + inParams.zw).a;
    }
    rgb *= inColor.rgb;
    alpha *= inColor.a;
    // Blend modes without an alpha factor.
    if (code >= 8) rgb *= alpha;
    outColor = vec4(rgb, alpha);
}
