// Batched textured quad: white mask/atlas texture x per-vertex tint, straight alpha.
precision mediump float;
varying highp vec2 v_uv;
varying mediump vec4 v_tint;
uniform sampler2D u_tex;
void main() {
  vec4 c = texture2D(u_tex, v_uv);
  gl_FragColor = vec4(c.rgb * v_tint.rgb, c.a * v_tint.a);
}
