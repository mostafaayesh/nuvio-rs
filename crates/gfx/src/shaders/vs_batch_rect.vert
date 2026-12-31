// Batched rounded-rect fill: per-vertex screen position, local rect offset, shape and colours.
// Same pixel convention as vs_src.vert (top-left origin, Y flipped into NDC).
attribute vec2 a_pos;
attribute vec2 a_local;
attribute vec4 a_shape; // half width, half height (incl. AA bleed), corner radius, unused
attribute vec4 a_top;
attribute vec4 a_bot;
uniform vec2 u_screen;
varying highp vec2 v_local;
varying highp vec4 v_shape;
varying mediump vec4 v_top;
varying mediump vec4 v_bot;
void main() {
  v_local = a_local;
  v_shape = a_shape;
  v_top = a_top;
  v_bot = a_bot;
  vec2 ndc = a_pos / u_screen * 2.0 - 1.0;
  gl_Position = vec4(ndc.x, -ndc.y, 0.0, 1.0);
}
