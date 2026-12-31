// Resting-poster image quad: screen pos, local pixel offset from the rect centre, texture uv.
attribute vec2 a_pos;
attribute vec2 a_local;
attribute vec2 a_uv;
uniform vec2 u_screen;
varying highp vec2 v_local;
varying highp vec2 v_uv;
void main() {
  v_local = a_local;
  v_uv = a_uv;
  vec2 ndc = a_pos / u_screen * 2.0 - 1.0;
  gl_Position = vec4(ndc.x, -ndc.y, 0.0, 1.0);
}
