# Little Meridian style guide

A guide to building interfaces, illustrations and games in the visual style of *Little Meridian*, a survival game by Jake Daniel. It assumes no particular platform or project.

Each section separates two kinds of information where it matters:

- **Game**: seen in, or said in, the [development video](https://www.youtube.com/watch?v=rvDt8avl7b4). Colours are measured from compressed video, so treat them as close, not exact.
- **Ours**: choices we made while applying the style to a real interface on a 320 × 240 screen. They work, but you can change them.

Borrow the technique, not the game's name, artwork or characters.

## 1. The style in brief

A cold, quiet landscape printed in very few inks, with one warm light in it.

Five rules carry the look. If you keep only these, it will still be recognisable:

1. **Few colours.** Each scene uses one family of about six tones, from near black to near white, all tinted the same way.
2. **Dither between tones.** Gradients are made of scattered pixels of two neighbouring tones, never of in-between colours.
3. **One warm accent.** Fire is the only colour outside the family. It marks what is alive, active or selected.
4. **Big dark shapes, thin light outlines.** Silhouettes are nearly flat, and a one-pixel light line separates dark from dark.
5. **Visible pixels.** Everything sits on one pixel grid, enlarged by whole numbers only.

## 2. Colour

### How a palette is built

A palette has eight colours: six tones and two versions of the accent.

| Name | Role in a picture | Role in a dark interface | Role in a light interface |
|---|---|---|---|
| T0 | Night, rock, silhouettes | Background | Main text |
| T1 | Deep shadow | Secondary text on the accent | Secondary text |
| T2 | Sky, distant shapes | Lines, empty tracks, icon grounds | Captions |
| T3 | Mid tone, shaded snow | Large shapes only | Large shapes only |
| T4 | Snow in shade | Captions | Lines, empty tracks |
| T5 | Lit snow, moon, outlines | Main text | Background |
| Fire | Flame, lamp | Accent, selection | Accent on dark shapes |
| Deep fire | Not used | Not used | Accent on the background |

- T0 is never pure black and T5 is never pure white. Both carry the tint.
- The tint may drift along the scale: violet shadows can end in peach highlights. This is what keeps so few colours from looking flat.
- Use one palette at a time. Change the whole palette to change the mood; don't add a colour.

### Ready-made palettes (ours)

| Palette | T0 | T1 | T2 | T3 | T4 | T5 | Fire | Deep fire | Mood |
|---|---|---|---|---|---|---|---|---|---|
| Snow | `#14182D` | `#272B45` | `#4A4F69` | `#7C8198` | `#B9BDCE` | `#ECEFFA` | `#FFD38C` | `#A8431C` | Clear night; a good default |
| Dusk | `#1E1326` | `#382140` | `#633A58` | `#955A70` | `#CF9590` | `#F8DCC4` | `#FFD38C` | `#9C2F45` | Sunset, romantic |
| Ember | `#22162A` | `#47303F` | `#7C5650` | `#B5875F` | `#E2B978` | `#FCEBC0` | `#FFB35C` | `#A3401A` | Firelight, close and warm |
| Storm | `#151B22` | `#2A343B` | `#4B5A5E` | `#75877F` | `#A9BBB0` | `#E0ECE1` | `#FFD38C` | `#9A4A1C` | Overcast, neutral |
| Moss | `#15171F` | `#262939` | `#484D50` | `#7F8A72` | `#B7C48F` | `#E9F2CB` | `#FFD08A` | `#8F4A14` | Moonlit, slightly eerie |
| Ice | `#0F1A26` | `#223343` | `#3F596B` | `#6D91A3` | `#ABCCD7` | `#E8F5F8` | `#FFC98A` | `#A04A1E` | Hard frost, clean |

### Palette files

- `little-meridian-palettes.png`: swatches with hex values, and each palette's dithered scale from T0 to T5.
- `little-meridian-palettes.json`: the same values for use in code. `tones` runs from T0 to T5.

### Making a new palette

1. Choose T0: very dark, with a clear tint.
2. Choose T5: very light, with either the same tint or a warmer one.
3. Place T1 to T4 between them in clearly visible steps of lightness. Let the hue drift gradually from T0 to T5.
4. Choose a fire that is warmer than every tone, and a deep fire for light backgrounds.
5. Dither a gradient from T0 to T5. If you see a hard band, move the two tones on either side of it closer together.
6. Check the contrast limits below.

### Measured from the video (game)

| Scene | Main tones, dark to light |
|---|---|
| Frosty day | `#131925` `#242C3A` `#717E8C` `#C0D3DD` `#DCF0F7` |
| Green night | `#151526` `#232338` `#818583` `#DAE3C2` |
| Violet evening | `#1E132D` `#261C36` `#5C4E6D` `#716182` |
| By the fire | `#30192D` `#826567` `#CFA983` `#F8D199` |
| Snowstorm | `#41414B` `#464750` `#61656C` `#868E93` `#A1A9AD` |

Weather also changes contrast. The storm uses only the middle of the scale, so it feels closed in. The clear night jumps from very dark to very light.

### Contrast

These are the contrast ratios of the six palettes above. Check any new palette against the same limits.

| Pair | Our range | Keep at least |
|---|---|---|
| Main text on background (T5 and T0) | 13.6 to 15.8 | 7 |
| Captions, dark interface (T4 on T0) | 7.1 to 10.3 | 4.5 |
| Captions, light interface (T2 on T5) | 5.4 to 7.3 | 4.5 |
| Fire on T0, or T0 text on fire | 9.7 to 12.7 | 7 |
| Deep fire on T5 | 5.1 to 5.7 | 4.5 |
| T3 on T0 | 3.4 to 5.4 | 3, large shapes only |

T2 on T0 is only 1.9 to 2.7. Use it for decoration, never for something people must see to use the interface.

### Using the accent

- Fire means one thing per screen: selected, on, or progress so far.
- Keep it to about a tenth of the screen. In the game, the campfire works because everything else is cold.
- Don't rely on it alone. Add a shape, a size change or a word for people who can't tell the colours apart.
- For errors and warnings, use words and an icon. A red would break the palette.

## 3. Dither

### Use blue noise

Blue noise scatters pixels evenly, with no clumps and no visible grid. It gives the soft, printed grain seen in the game's skies.

| Method | Result | Use it? |
|---|---|---|
| Blue noise | Even grain | Yes |
| Bayer matrix | Regular crosshatch, reads as "old computer" | Only if you want that |
| White noise | Clumpy, dirty | No |
| Error diffusion | Good on stills, but shimmers when anything moves | Still pictures only |

A 32 × 32 tile repeated across the picture was enough for us at up to 240 pixels wide. Use 64 × 64 or 128 × 128 for larger areas, where the repeat may start to show.

### The formula

With six tones, brightness `tone` from 0 to 1 and noise from 0 to just under 1:

`index = floor(tone × 5 + noise)`

A brightness that falls exactly on a tone stays flat; anything between two tones becomes a mix of those two only.

### Rules

- Dither pictures, skies, large shadows and frames.
- Never dither text, icons or thin lines. Keep a flat ground behind text.
- Leave some areas completely flat. The grain needs somewhere quiet to be seen against.
- Fix the noise to the picture when the picture moves as a whole, as when scrolling. Fix it to the screen when a 3D camera moves.
- Apply dither last, at final size. Never resize a dithered picture except by whole numbers.
- Save as PNG or another lossless format. JPEG and video compression smear the grain.

### Reference code

Plain JavaScript with no dependencies. `blueNoise` runs once; store its result. In a shader, use the noise as a repeating texture with nearest sampling and apply the same formula per pixel.

```js
// A tile of side x side thresholds from 0 to just under 1.
// Each next threshold goes where it is furthest from those before it.
function blueNoise(side = 32, seed = 7) {
  const count = side * side;
  const out = new Float32Array(count);
  const near = new Float64Array(count);
  for (let i = 0; i < count; i++) {
    seed = (seed * 16807) % 2147483647;
    near[i] = (seed / 2147483647) * 1e-3;
  }
  for (let rank = 0; rank < count; rank++) {
    let place = 0;
    for (let i = 1; i < count; i++) if (near[i] < near[place]) place = i;
    out[place] = rank / count;
    near[place] = Infinity;
    for (let dy = -7; dy <= 7; dy++) {
      for (let dx = -7; dx <= 7; dx++) {
        const x = ((place % side) + dx + side) % side;
        const y = (Math.floor(place / side) + dy + side) % side;
        near[y * side + x] += Math.exp(-(dx * dx + dy * dy) / 4.2);
      }
    }
  }
  return out;
}

// Maps RGBA pixels, in place, to `tones`: [r, g, b] colours, dark to light.
function dither(pixels, width, tones, noise, side = 32) {
  const count = pixels.length / 4;
  const light = new Float32Array(count);
  for (let i = 0; i < count; i++) {
    const [r, g, b] = pixels.subarray(i * 4, i * 4 + 3);
    light[i] = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
  }
  // Stretch the contrast, but leave out the extreme 2% at each end.
  // The least range keeps a plain white picture white.
  const sorted = Float32Array.from(light).sort();
  let low = sorted[Math.floor(count * 0.02)];
  const range = sorted[Math.floor(count * 0.98)] - low;
  const least = 0.25;
  if (range < least) low -= ((least - range) * low) / (1 - range);
  const gain = 1 / Math.max(range, least);
  for (let i = 0; i < count; i++) {
    const tone = Math.min(1, Math.max(0, (light[i] - low) * gain));
    const x = i % width;
    const y = Math.floor(i / width);
    const grain = noise[(y % side) * side + (x % side)];
    const step = Math.floor(tone * (tones.length - 1) + grain);
    pixels.set(tones[Math.min(step, tones.length - 1)], i * 4);
  }
}
```

### Photos and covers

1. Resize the picture to its final size in art pixels.
2. Pick a palette by the picture's main hue. Weight each pixel by how colourful it is, so a grey background doesn't decide.
3. Run `dither`.

Our hue ranges, in degrees:

| Main hue | Palette |
|---|---|
| 22 to 61 | Ember |
| 62 to 164 | Moss |
| 165 to 206 | Ice |
| 207 to 289 | Snow |
| 290 to 21 | Dusk |
| Hardly any colour | Storm |

Faces survive well at about 128 pixels wide. Small text inside a picture does not, so repeat it as real text.

## 4. Shape and composition

- **Layers.** Stack three to five: sky, distant mountain, middle ground, near ground, one object. Give each layer its own range of tones.
- **Silhouettes.** A shape should be readable when filled with T0. Give it an irregular edge; avoid perfect triangles and curves.
- **Outlines.** One art pixel wide, T5 against dark and T0 or T1 against light. Outline only where two similar tones meet. The game also does this "for the objects that want them", not for everything.
- **Shadows.** Hard-edged and a full tone or more darker. No blur.
- **Texture.** Marks follow the surface: wind lines on snow, streaks in cloud, gullies down a slope.
- **Light.** One source per scene, such as a moon, sun or fire. Its glow is a dithered gradient.
- **Empty space.** Leave much of the picture as calm sky, snow or sea.

### Generated landscapes

A landscape drawn from a seed makes a good placeholder for a missing picture, an empty state or a user without a photo. The same name always gives the same place. Vary these:

- Summit position, height and slopes, with an optional second peak
- Moon position and size
- Weather: streaky clouds, stars or snowfall
- Tree clumps and the tilt of the near ground
- Palette

Draw it as brightness from 0 to 1 first, then dither it, exactly like a photo.

## 5. Type

- **Game:** a sturdy slab serif drawn on the pixel grid, bold for titles and lighter in tone for labels. It gives a journal or field-guide feel.
- **Ours:** a smooth, slightly condensed sans serif, which stays easier to read at 13 to 25 pixels on a small screen.

Choose one of the two for the whole product:

| Choose | When |
|---|---|
| Pixel slab serif | Games, story, few words, large sizes |
| Smooth sans serif | Tools, long lists, small text, many languages |

- Two weights and three or four sizes are enough.
- Show importance with size and tone (T5, then T4), not with more colours.
- Use a pixel font only at its designed size or whole multiples of it.
- Check that the font covers every script you need before you commit to it.

## 6. Interface parts

| Part | How it looks |
|---|---|
| Panel | Flat T0. **Game:** a frame two or three pixels thick made of dither, not a solid line |
| Divider | **Game:** a doubled, slightly broken line in T2 |
| Slot or empty box | One-pixel T2 outline, no fill |
| Selected slot | The same outline in T5. **Game** |
| Selected row or main button | Filled with fire, T0 text. **Ours** |
| Other rows | Plain text on the background, no boxes |
| Switch | An icon on a round ground: T2 when off, fire when on |
| Progress or level | T2 track, fire for the part done, a small T5 pointer |
| Icon | One flat colour, simple silhouette, same grid as everything else |
| Focus | Fire fill, or a T5 outline two pixels thick |
| Disabled | Text in T3 with the reason in words, as T3 contrast is low |

- Avoid blurred shadows, transparent glass, smooth gradients and glows.
- Show depth by overlapping flat shapes with a thin edge line.
- Put the picture beside or behind a flat panel. Don't run text over a dithered picture.
- Show a picture once. Filling space with a mirrored or repeated copy looks like a mistake; use flat background instead.

## 7. Motion

- Move flat shapes, and keep pictures still behind them where you can.
- Change pictures by **dissolving through the noise**: a pixel switches to the new picture once progress passes its threshold. It needs no extra colours and suits the style.
- Don't scale a dithered picture during an animation. The grain crawls and shimmers.
- Move by whole art pixels.
- Ambient movement such as snow, smoke or a flicker should be slow and sparse, and never behind text.
- We used about 560 ms for a large screen change. Keep feedback to a press immediate.
- When the system asks for reduced motion, switch directly and stop ambient movement.

## 8. Rendering in 3D

The game's developer describes this method. It avoids computing millions of colours only to throw them away:

1. Render the scene into an ordinary RGB target, but store data in the channels instead of colour.
   - **Green:** tone, meaning how light or dark the pixel is. All textures are greyscale.
   - **Blue:** a region number. Outlines go where neighbouring regions differ.
   - **Red:** eight on/off flags, for things such as selection highlight, transparency or level of detail.
2. Add shadow by lowering tone: a baked horizon map for terrain, facing away from the sun for cheap shading, and true cast shadows only close to the camera.
3. In a final pass, draw outlines, dither the tone and look up the palette.

Because colour is only applied in the last step, changing the palette changes the whole world at no cost. For this to work, turn off anti-aliasing, texture filtering and colour correction on the data target. Those would blend region numbers and flags into wrong values.

## 9. Pixel size

- Pick one art pixel size for the whole screen. In the video, it is about 2 × 2 pixels at 1080p, or roughly 960 × 540.
- On a dense phone or laptop screen, start at 2 or 3 device pixels per art pixel and check from normal viewing distance.
- Enlarge with nearest-neighbour. In CSS, use `image-rendering: pixelated`.
- Smooth text over pixelated pictures is fine. Two different sizes of visible pixel are not.

## 10. Starter tokens

The Snow palette for the web. Replace the first eight values to change palette; the roles stay the same.

```css
:root {
  --t0: #14182d;
  --t1: #272b45;
  --t2: #4a4f69;
  --t3: #7c8198;
  --t4: #b9bdce;
  --t5: #eceffa;
  --fire: #ffd38c;
  --fire-deep: #a8431c;

  --background: var(--t0);
  --text: var(--t5);
  --caption: var(--t4);
  --line: var(--t2);
  --accent: var(--fire);
  --selected: var(--fire);
  --on-selected: var(--t0);
}

[data-theme="light"] {
  --background: var(--t5);
  --text: var(--t0);
  --caption: var(--t2);
  --line: var(--t4);
  --accent: var(--fire-deep);
  --selected: var(--t0);
  --on-selected: var(--fire);
}

.picture {
  image-rendering: pixelated;
}
```

## 11. Checklist

- [ ] The screen uses one palette and one accent.
- [ ] The accent has one meaning on this screen.
- [ ] No in-between colours appear in pictures or gradients.
- [ ] Text sits on a flat ground and meets the contrast limits.
- [ ] Some large areas are completely flat.
- [ ] Main shapes are readable as plain silhouettes.
- [ ] All visible pixels are the same size.
- [ ] Nothing dithered is scaled, blurred or saved as JPEG.
- [ ] Selection and state are clear without colour.
- [ ] The screen works with motion turned off.
