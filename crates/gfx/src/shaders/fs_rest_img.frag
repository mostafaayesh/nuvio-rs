// Resting-poster image: rounded-rect cover mask plus the fixed Dusk rest grade, applied in the
// shader so only one full-colour texture is stored/uploaded per poster (no CPU-graded duplicate).
precision mediump float;
varying highp vec2 v_local;
varying highp vec2 v_uv;
uniform sampler2D u_tex;
uniform vec4 u_half; // half width, half height, corner radius, unused
uniform vec4 u_tint;
void main() {
  vec4 c = texture2D(u_tex, v_uv);
  float luma = dot(c.rgb, vec3(0.299, 0.587, 0.114));
  vec3 graded = (vec3(luma) + 0.70 * (c.rgb - vec3(luma))) * vec3(0.68, 0.735, 0.80)
    + vec3(5.0, 9.0, 14.0) / 255.0;
  vec2 q = abs(v_local) - (u_half.xy - vec2(u_half.z));
  float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - u_half.z;
  float cov = clamp(0.5 - d, 0.0, 1.0);
  vec3 rgb = graded * u_tint.rgb;
  gl_FragColor = vec4(rgb, u_tint.a * cov);
}
