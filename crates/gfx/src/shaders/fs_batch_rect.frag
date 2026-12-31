// Batched rounded-rect fill (vertical two-stop gradient, straight alpha coverage in .a only).
// Matches fs_src.frag's SDF fill without its rim/focus/pill fields: every sprite is uniform-filled
// or a top/bottom gradient, and the vertex buffer carries the per-rect shape and colours.
precision mediump float;
varying highp vec2 v_local;
varying highp vec4 v_shape;
varying mediump vec4 v_top;
varying mediump vec4 v_bot;
void main() {
  highp vec2 halfp = v_shape.xy;
  highp float radius = v_shape.z;
  highp vec2 q = abs(v_local) - halfp + vec2(radius);
  highp float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
  float cov = clamp(0.5 - d, 0.0, 1.0);
  float t = clamp(v_local.y / (2.0 * halfp.y) + 0.5, 0.0, 1.0);
  vec4 col = mix(v_top, v_bot, t);
  gl_FragColor = vec4(col.rgb, col.a * cov);
}
