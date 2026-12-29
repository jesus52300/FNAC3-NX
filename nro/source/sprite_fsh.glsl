#version 460

layout (location = 0) in vec2 inUV;
layout (location = 1) in vec4 inColor;
layout (location = 2) in float inEffect;
layout (location = 3) flat in vec4 inParams;

layout (location = 0) out vec4 outColor;

layout (binding = 0) uniform sampler2D sprite;
layout (binding = 1) uniform sampler2D keyTex;

// Random number 0..1 of GrainPS2.fx for a place in the texture.
float grain(vec2 at)
{
    const vec4 a = vec4(97.40909, 148.41316, 56.20541, 44.687805);
    vec4 r = vec4(at, at);
    for (int i = 0; i < 3; i++) {
        r.x = fract(dot(r, a));
        r.y = fract(dot(r, a));
        r.z = fract(dot(r, a));
        r.w = fract(dot(r, a));
    }
    return r.x;
}

// red + green * 256 + blue * 65536
vec3 color(float value)
{
    return mod(floor(value / vec3(1.0, 256.0, 65536.0)), 256.0) / 255.0;
}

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
        // DirBlur: five or seven samples along a line.
        vec2 far = inParams.xy, mid = far * 0.66, near = far * 0.33;
        vec4 sum = texel + texture(sprite, inUV + far) + texture(sprite, inUV - far) +
                   texture(sprite, inUV + mid) + texture(sprite, inUV - mid) +
                   (texture(sprite, inUV + near) + texture(sprite, inUV - near)) * inParams.z;
        sum /= 5.0 + 2.0 * inParams.z;
        rgb = sum.rgb;
        alpha = sum.a;
    } else if (effect == 4) {
        // The flashlight in the darkness of the night.
        rgb *= 1.0 - texture(keyTex, inUV * inParams.xy + inParams.zw).a;
    } else if (effect == 5) {
        rgb *= max(1.0 - grain(inUV + inParams.x) * inParams.y, 0.0);
    } else if (effect == 6) {
        // Replace a colour, then SimpleMask. BC1 moves the colours a little.
        if (all(lessThan(abs(rgb - color(inParams.x)), vec3(16.0 / 255.0))))
            rgb = color(inParams.y);
        rgb = mix(rgb, color(inParams.z), inParams.w);
    }
    rgb *= inColor.rgb;
    alpha *= inColor.a;
    // Blend modes without an alpha factor.
    if (code >= 8) rgb *= alpha;
    outColor = vec4(rgb, alpha);
}
