import {
  AlwaysStencilFunc,
  Color,
  DoubleSide,
  EqualStencilFunc,
  FrontSide,
  LessDepth,
  Matrix4,
  NotEqualStencilFunc,
  ReplaceStencilOp,
  ShaderMaterial,
  Vector2,
  Vector3,
  type ShaderMaterialParameters,
  type Texture,
} from "three"

import { FALLOFF } from "./area"

/** The primer on every figure, as in the engine's pictures. */
export const CLAY = new Color("#bdb9b0")
/** No print has more colours. */
export const MOST_FILAMENTS = 4
/** What a change added, and what it took off. */
const ADDED = new Color("#2a64c8")
const GONE = new Color("#c23a28")

/** Distances up to this many mm between the figure before and after a change are none: no printer shows them. */
const SAME = 0.08

/** Values that all materials of the figure share. */
export const shared = {
  /** Middle, reach and strength of the area of a repair, and where it ends below. A reach of 0 shows none. */
  areaAt: { value: new Vector3() },
  areaReach: { value: 0 },
  areaAbove: { value: 0 },
  areaStrength: { value: 0 },
  areaIsEven: { value: false },
  areaColor: { value: new Color() },
  /** Upper side of raised letters. */
  letters: { value: -1e9 },
  /** Everything below this height is pale. */
  cut: { value: -1e9 },
  pale: { value: new Color() },
}

const VERTEX = /* glsl */ `
  uniform float nearer;
  uniform float rise;
  uniform float baseTop;
  uniform mat4 way;
  centroid varying vec3 place;
  varying vec3 facing;
  varying vec3 before;
  #ifdef USE_COLOR
    varying vec3 paint;
  #endif
  #ifdef DYED
    attribute float filament;
    attribute vec3 own;
    attribute float marked;
    varying float isMarked;
    varying vec4 shares;
    varying vec3 mixed_;
  #endif
  void main() {
    #ifdef USE_COLOR
      paint = color.rgb;
    #endif
    #ifdef DYED
      shares = vec4(equal(ivec4(int(filament + 0.5)), ivec4(0, 1, 2, 3)));
      mixed_ = own;
      isMarked = marked;
    #endif
    place = position;
    // The figure of before stands where the one of after does. Its base doesn't move.
    if (place.z > baseTop + 0.01) place.z += rise;
    vec4 seen = viewMatrix * way * vec4(place, 1.0);
    facing = mat3(viewMatrix) * mat3(way) * normal;
    before = seen.xyz;
    if (nearer != 0.0) {
      // Towards the eye, so far that the surface comes "nearer" mm out of itself. It stays where it is in the picture.
      vec3 sight = normalize(seen.xyz);
      seen.xyz -= sight * nearer / max(abs(dot(sight, normalize(facing))), 0.15);
    }
    gl_Position = projectionMatrix * seen;
  }`

/** Light as in the engine's pictures: the main lamp at the upper left, a weak one opposite, and some from everywhere. */
const FRAGMENT = /* glsl */ `
  uniform vec3 clay;
  uniform vec3 areaAt;
  uniform float areaReach;
  uniform float areaAbove;
  uniform float areaStrength;
  uniform bool areaIsEven;
  uniform vec3 areaColor;
  uniform float letters;
  uniform float cut;
  uniform vec3 pale;
  uniform float above;
  uniform mat4 nameBox;
  uniform float letterPart;
  // Never outside of its triangle: at the rim of a base, that would be above it.
  centroid varying vec3 place;
  varying vec3 facing;
  varying vec3 before;
  #ifdef USE_COLOR
    varying vec3 paint;
  #endif
  #ifdef DYED
    uniform vec3 filaments[${MOST_FILAMENTS}];
    // How near the points of each filament are. The nearest ones count, so borders run across the triangles and not in a zigzag
    // along them. A base and its letters have points of their own.
    varying vec4 shares;
    // In full colour, each point has a colour of its own.
    uniform bool isFull;
    varying vec3 mixed_;
    // Whether it lies in the marking that somebody has chosen.
    varying float isMarked;
  #endif
  ${FALLOFF}
  // The normals at the points are the mean of what meets there. That rounds small triangles as it should, but smears light
  // over edges and over large ones, such as the top of a base. How far the surface would bulge out of its triangle, in mm,
  // tells them apart.
  vec3 rounded() {
    vec3 mean = normalize(facing) * (gl_FrontFacing ? 1.0 : -1.0);
    vec3 right = dFdx(before);
    vec3 up = dFdy(before);
    vec3 flat_ = normalize(cross(right, up));
    float bend = max(length(dFdx(mean)) / length(right), length(dFdy(mean)) / length(up));
    float bulge = (1.0 - dot(mean, flat_)) / max(bend, 1e-5);
    return normalize(mix(mean, flat_, smoothstep(0.004, 0.012, bulge)));
  }
  void main() {
    if (place.z < above) discard;
    if (letterPart != 0.0) {
      vec3 in_ = (nameBox * vec4(place, 1.0)).xyz;
      // The first height is that of the base. Where the letters go, nothing of them may stay.
      bool isLetter = all(greaterThan(in_, vec3(-0.02, -0.04, letterPart < 0.0 ? -1.0 : 0.02))) && all(lessThan(in_, vec3(1.02, 1.04, 1.06)));
      if (isLetter == (letterPart < 0.0)) discard;
    }
    #ifdef USE_COLOR
      vec3 normal = normalize(facing) * (gl_FrontFacing ? 1.0 : -1.0);
    #elif defined(EACH_TRIANGLE)
      vec3 normal = normalize(cross(dFdx(before), dFdy(before)));
    #else
      vec3 normal = rounded();
    #endif
    float lamps = max(dot(normal, vec3(-0.628, 0.523, 0.576)), 0.0) + 0.17 * max(dot(normal, vec3(0.62, -0.25, 0.744)), 0.0);
    // Colours have to stay clear in the shadow, dark fur above all. With less light, a figure looks darker than its photo.
    float inColour = 0.55 + 0.5 * lamps;
    #ifdef USE_COLOR
      vec3 light = sRGBTransferEOTF(vec4(paint, 1.0)).rgb * inColour;
    #elif defined(DYED)
      // Even black plastic shines a little. Without that, nobody would see the form of a black figure.
      float most = max(max(shares.x, shares.y), max(shares.z, shares.w));
      vec3 dye = shares.x == most ? filaments[0] : shares.y == most ? filaments[1] : shares.z == most ? filaments[2] : filaments[3];
      vec3 own = isFull ? sRGBTransferEOTF(vec4(mixed_, 1.0)).rgb : dye;
      vec3 light = own * inColour + 0.03 * lamps * lamps;
    #else
      vec3 light = clay * (0.07 + lamps);
    #endif
    // Letters are flat on top, and nothing else there is as flat.
    if (abs(place.z - letters) < 0.05) {
      vec3 flat_ = normalize(cross(dFdx(before), dFdy(before)));
      if (dot(flat_, viewMatrix[2].xyz) > 0.9999) light *= 0.45;
    }
    if (areaReach > 0.0 && place.z > areaAbove) {
      float away = distance(place, areaAt);
      float width = areaIsEven ? 1.5 : 0.5;
      float rim = 1.0 - smoothstep(width, width + 1.0, abs(away - areaReach) / fwidth(away));
      float tint = max(0.75 * areaStrength * (areaIsEven ? step(away, areaReach) : falloff(away, areaReach)), 0.6 * rim);
      // A dot can be as small as an eye, and a light rim shows it on dark fur, too.
      vec3 shown = areaIsEven ? mix(areaColor, vec3(1.0), rim) : areaColor;
      light = mix(light, shown * (0.35 + 0.9 * lamps), tint);
    }
    #ifdef DYED
      light = mix(light, areaColor * (0.35 + 0.9 * lamps), 0.75 * step(0.5, isMarked));
    #endif
    if (place.z < cut) light = mix(light, pale, 0.75);
    gl_FragColor = sRGBTransferOETF(vec4(light, 1.0));
  }`

function clay(color: Color, more: ShaderMaterialParameters, nearer = 0): ShaderMaterial {
  const own = {
    clay: { value: color },
    /** The colours of a figure, with DYED. Without its own number, a point has the first one. */
    filaments: { value: Array.from({ length: MOST_FILAMENTS }, () => color) },
    isFull: { value: false },
    nearer: { value: nearer },
    rise: { value: 0 },
    baseTop: { value: 0 },
    /** Nothing is drawn below this height. */
    above: { value: -1e9 },
    /** Moves everything, for a change that is only being tried out. All other values count before that. */
    way: { value: new Matrix4() },
    /** Leaves the letters of the name out if it is -1, and everything else if it is 1. */
    letterPart: { value: 0 },
    nameBox: { value: new Matrix4() },
  }
  return new ShaderMaterial({
    uniforms: { ...shared, ...own },
    vertexShader: VERTEX,
    fragmentShader: FRAGMENT,
    ...more,
  })
}

/**
 * The materials of the figure. After a change, five drawings tell what it did, in this order:
 *
 * 1. `before`: the old figure, only its depth, moved a little towards the eye.
 * 2. `probe`: the new one, only where it is still nearer. That is what was added; the stencil remembers it.
 * 3. After the depth is wiped, `figure` and `added` draw the new figure, each on its side of the stencil.
 * 4. `gone`: the old one again, moved a little away. What still stands in front was taken off.
 *
 * A base has no colours: it follows the figure by itself, and its rim would shine blue after every repair of a foot.
 */
export function figureMaterials() {
  const silent = { colorWrite: false }
  const onlyAdded = { stencilWrite: true, stencilRef: 1, stencilFunc: EqualStencilFunc }
  return {
    figure: clay(CLAY, {
      side: FrontSide,
      stencilWrite: false,
      stencilRef: 1,
      stencilFunc: NotEqualStencilFunc,
      defines: { DYED: "" },
    }),
    raw: clay(CLAY, { side: DoubleSide, vertexColors: true }),
    // Some raw models have no colours, such as those in STL files. Many triangles of an AI model face the wrong way, so the
    // mean at a point says nothing, and every triangle gets its own light.
    rawGrey: clay(CLAY, { side: DoubleSide, defines: { EACH_TRIANGLE: "" } }),
    before: clay(CLAY, silent, SAME),
    probe: clay(CLAY, {
      ...silent,
      depthFunc: LessDepth,
      stencilWrite: true,
      stencilRef: 1,
      stencilFunc: AlwaysStencilFunc,
      stencilZPass: ReplaceStencilOp,
    }),
    added: clay(ADDED, onlyAdded),
    gone: clay(GONE, { depthFunc: LessDepth }, -SAME),
    // A base and a name that are only being tried out.
    plate: clay(CLAY, { side: FrontSide }),
    letters: clay(CLAY, { side: DoubleSide, defines: { DYED: "" } }),
  }
}
export type FigureMaterials = ReturnType<typeof figureMaterials>

/** Writes the place on the figure into a pixel instead of its colour. */
export const placeMaterial = () =>
  new ShaderMaterial({
    side: DoubleSide,
    vertexShader: `
      varying vec3 place;
      void main() {
        place = position;
        gl_Position = projectionMatrix * viewMatrix * vec4(position, 1.0);
      }`,
    fragmentShader: "varying vec3 place; void main() { gl_FragColor = vec4(place, 1.0); }",
  })

/** White wherever the figure is, for its outline. */
export const shapeMaterial = () =>
  new ShaderMaterial({
    side: DoubleSide,
    vertexShader: "void main() { gl_Position = projectionMatrix * viewMatrix * vec4(position, 1.0); }",
    fragmentShader: "void main() { gl_FragColor = vec4(1.0); }",
  })

/** How far above the mat a figure still darkens it, in mm. */
const SHADOW = 12

/** Seen from below: how close the figure is to the mat. */
export const shadowMaterial = () =>
  new ShaderMaterial({
    side: DoubleSide,
    vertexShader: `
      varying float height;
      void main() {
        height = position.z;
        gl_Position = projectionMatrix * viewMatrix * vec4(position, 1.0);
      }`,
    fragmentShader: `varying float height; void main() { gl_FragColor = vec4(1.0 - height / ${SHADOW}.0); }`,
  })

/** A sheet with rounded corners: the cutting mat with its squares, or the plane of a cut. */
export function sheetMaterial(shadow: Texture | null): ShaderMaterial {
  return new ShaderMaterial({
    transparent: true,
    side: shadow ? FrontSide : DoubleSide,
    depthWrite: false,
    defines: shadow ? { MAT: 1 } : {},
    uniforms: {
      half_: { value: new Vector2() },
      squares: { value: new Vector2() },
      floor_: { value: new Color() },
      line: { value: new Color() },
      lineAlpha: { value: 1 },
      alpha: { value: 1 },
      shadow: { value: shadow },
    },
    vertexShader: `
      uniform vec2 half_;
      varying vec2 at;
      void main() {
        at = position.xy * half_;
        gl_Position = projectionMatrix * modelViewMatrix * vec4(at, 0.0, 1.0);
      }`,
    fragmentShader: `
      uniform vec2 half_;
      uniform vec2 squares;
      uniform vec3 floor_;
      uniform vec3 line;
      uniform float lineAlpha;
      uniform float alpha;
      uniform sampler2D shadow;
      varying vec2 at;
      const float CORNER = 4.0;
      void main() {
        vec2 corner = abs(at) - half_ + CORNER;
        float outside = length(max(corner, 0.0)) + min(max(corner.x, corner.y), 0.0) - CORNER;
        float pixel = fwidth(outside);
        float cover = 1.0 - smoothstep(-pixel, 0.0, outside);
        vec3 color = floor_;
        #ifdef MAT
          // Lines are 1.25 pixels wide, however far away. Where squares get as small as a few pixels, they fade.
          vec2 width = fwidth(at);
          vec2 away = abs(fract(at / 10.0 - 0.5) - 0.5) * 10.0;
          vec2 lines = (1.0 - smoothstep(0.4, 1.4, away / width)) * smoothstep(0.35, 0.12, width / 10.0);
          vec2 within = step(abs(at), squares + width);
          float grid = max(lines.x, lines.y) * within.x * within.y;
          color = mix(color, line, grid * lineAlpha);
          // The mean of places all around: the nearer the figure, the darker.
          float dark = 0.0;
          for (int i = 0; i < 32; i++) {
            float way = float(i) * 2.39996;
            vec2 step_ = 9.0 * sqrt((float(i) + 0.5) / 32.0) * vec2(cos(way), sin(way));
            // Smaller pictures of the shadow, or each of the 32 places would leave an edge.
            dark += textureLod(shadow, (at + step_) / (2.0 * half_) + 0.5, 3.0).r;
          }
          color *= 1.0 - 0.42 * dark / 32.0;
          gl_FragColor = vec4(color, cover);
        #else
          float rim = smoothstep(-2.5 * pixel, -1.5 * pixel, outside);
          gl_FragColor = vec4(mix(color, line, rim), cover * mix(alpha, 1.0, rim));
        #endif
      }`,
  })
}
