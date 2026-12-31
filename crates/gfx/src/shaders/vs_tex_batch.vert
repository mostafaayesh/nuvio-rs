// Batched textured quads (one texture/atlas per draw): screen pos, uv and straight-alpha tint.
attribute vec2 a_pos;
attribute vec2 a_uv;
attribute vec4 a_tint;
uniform vec2 u_screen;
varying highp vec2 v_uv;
varying mediump vec4 v_tint;
void main() {
  v_uv = a_uv;
  v_tint = a_tint;
  vec2 ndc = a_pos / u_screen * 2.0 - 1.0;
  gl_Position = vec4(ndc.x, -ndc.y, 0.0, 1.0);
}
