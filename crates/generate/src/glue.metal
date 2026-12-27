// The kernels for the light steps between the heavy ones. All arithmetic in f32, one rounding at the end.
//
// `heads` and `bias_gelu` are built like `f_qprep` and `f_bias_gelu` of trellis2-metal, which is under the Apache License
// 2.0, Copyright 2026 Suvaditya Mukherjee. They were changed for the layouts here. Its NOTICE is in assets/licences.txt.
#include <metal_stdlib>
using namespace metal;

struct P { uint a, b, c, d; };

// Layer norm over the last dimension, then y = norm * (one + scale) + shift.  m = [shift | scale]
template <typename T>
[[kernel]] void norm(const device T* x [[buffer(0)]], const device float* m [[buffer(1)]], device T* y [[buffer(2)]],
                     constant P& p [[buffer(3)]],  // a = width, b = add one to the scale, c = epsilon as bits
                     uint row [[threadgroup_position_in_grid]], uint t [[thread_index_in_simdgroup]]) {
  const uint w = p.a, g = w / 4;
  const device vec<T, 4>* r = (const device vec<T, 4>*)(x + size_t(row) * w);
  device vec<T, 4>* o = (device vec<T, 4>*)(y + size_t(row) * w);
  const device float4* shift = (const device float4*)m;
  const device float4* scale = shift + g;
  const float one = p.b;
  float s = 0;
  for (uint i = t; i < g; i += 32) s += dot(float4(r[i]), float4(1));
  const float mean = simd_sum(s) / w;
  float q = 0;
  for (uint i = t; i < g; i += 32) { const float4 v = float4(r[i]) - mean; q += dot(v, v); }
  const float inv = rsqrt(simd_sum(q) / w + as_type<float>(p.c));
  for (uint i = t; i < g; i += 32) o[i] = vec<T, 4>((float4(r[i]) - mean) * inv * (one + scale[i]) + shift[i]);
}

// raw [n, parts, 12, 128] is the product of a linear layer without its bias. Adds the bias, applies the root-mean-square
// norm with gamma and the rotary embedding to the first `normed` parts, and writes [parts, 12, n, 128].
template <typename T>
[[kernel]] void heads(const device T* raw [[buffer(0)]], const device T* bias [[buffer(1)]], const device float* gamma [[buffer(2)]],
                      const device float4* rope [[buffer(3)]],  // [n, 32] of (cos0, sin0, cos1, sin1)
                      device T* out [[buffer(4)]], constant P& p [[buffer(5)]],  // a = n, b = parts, c = normed, d = rope
                      uint2 tg [[threadgroup_position_in_grid]], uint head [[simdgroup_index_in_threadgroup]],
                      uint t [[thread_index_in_simdgroup]]) {
  const uint part = tg.x, row = tg.y, e = (part * 12 + head) * 32 + t;
  float4 v = float4(((const device vec<T, 4>*)raw)[size_t(row) * p.b * 384 + e]) + float4(((const device vec<T, 4>*)bias)[e]);
  if (part < p.c) {
    const float n = sqrt(simd_sum(dot(v, v)));
    v *= ((const device float4*)gamma)[e] * (11.313708498984761f / max(n, 1e-12f));
    if (p.d) {
      const float4 r = rope[size_t(row) * 32 + t];
      v = float4(v.x * r.x - v.y * r.y, v.x * r.y + v.y * r.x, v.z * r.z - v.w * r.w, v.z * r.w + v.w * r.z);
    }
  }
  ((device vec<T, 4>*)out)[(size_t(part * 12 + head) * p.a + row) * 32 + t] = vec<T, 4>(v);
}

// [12, n, 128] -> [n, 1536]
template <typename T>
[[kernel]] void merge(const device vec<T, 4>* x [[buffer(0)]], device vec<T, 4>* y [[buffer(1)]], constant P& p [[buffer(2)]],
                      uint2 i [[thread_position_in_grid]]) {
  y[size_t(i.y) * 384 + i.x] = x[(size_t(i.x / 32) * p.a + i.y) * 32 + i.x % 32];
}

// x = gelu(x + bias), tanh form, in place
template <typename T>
[[kernel]] void bias_gelu(device vec<T, 4>* x [[buffer(0)]], const device vec<T, 4>* bias [[buffer(1)]], constant P& p [[buffer(2)]],
                          uint2 i [[thread_position_in_grid]]) {
  const size_t k = size_t(i.y) * p.a + i.x;
  const float4 v = float4(x[k]) + float4(bias[i.x]);
  const float4 u = 0.7978845608028654f * (v + 0.044715f * v * v * v);
  x[k] = vec<T, 4>(0.5f * v * (1 + tanh(clamp(u, -20.0f, 20.0f))));  // tanh overflows for large values with fast maths
}

// h = x + gate * (h + bias), in place on h; without a gate h = x + h + bias
template <typename T>
[[kernel]] void residual(device vec<T, 4>* h [[buffer(0)]], const device vec<T, 4>* x [[buffer(1)]], const device vec<T, 4>* bias [[buffer(2)]],
                         const device float4* gate [[buffer(3)]], constant P& p [[buffer(4)]], uint2 i [[thread_position_in_grid]]) {
  const size_t k = size_t(i.y) * p.a + i.x;
  const float4 v = float4(h[k]) + float4(bias[i.x]);
  h[k] = vec<T, 4>(float4(x[k]) + (p.b ? gate[i.x] * v : v));
}

// x = x + bias, in place
template <typename T>
[[kernel]] void add_bias(device vec<T, 4>* x [[buffer(0)]], const device vec<T, 4>* bias [[buffer(1)]], constant P& p [[buffer(2)]],
                     uint2 i [[thread_position_in_grid]]) {
  const size_t k = size_t(i.y) * p.a + i.x;
  x[k] = vec<T, 4>(float4(x[k]) + float4(bias[i.x]));
}

// [m, 27] rows of the neighbours -> [m, 27 * c]; the id 0xFFFFFFFF gives zeros
template <typename T>
[[kernel]] void gather(const device vec<T, 4>* x [[buffer(0)]], const device uint* ids [[buffer(1)]], device vec<T, 4>* y [[buffer(2)]],
                       constant P& p [[buffer(3)]], uint2 i [[thread_position_in_grid]]) {
  const uint id = ids[size_t(i.y) * 27 + i.x / p.a];
  y[size_t(i.y) * 27 * p.a + i.x] = id == 0xFFFFFFFF ? vec<T, 4>(0) : x[size_t(id) * p.a + i.x % p.a];
}

// out = y + bias, into a slice of a larger tensor
template <typename T>
[[kernel]] void store_bias(device vec<T, 4>* out [[buffer(0)]], const device vec<T, 4>* y [[buffer(1)]], const device vec<T, 4>* bias [[buffer(2)]],
                           constant P& p [[buffer(3)]], uint2 i [[thread_position_in_grid]]) {
  const size_t k = size_t(i.y) * p.a + i.x;
  out[k] = vec<T, 4>(float4(y[k]) + float4(bias[i.x]));
}

// Channels of a parent to its children: row j of y is slice ids[j] of x (a values wide), each value b times
template <typename T>
[[kernel]] void children(const device T* x [[buffer(0)]], const device uint* ids [[buffer(1)]], device T* y [[buffer(2)]],
                         constant P& p [[buffer(3)]], uint2 i [[thread_position_in_grid]]) {
  y[size_t(i.y) * p.a * p.b + i.x] = x[size_t(ids[i.y]) * p.a + i.x / p.b];
}

#define make(name, T) template [[host_name(#name "_" #T)]] [[kernel]] decltype(name<T>) name<T>;
#define all(T) make(norm, T) make(heads, T) make(merge, T) make(bias_gelu, T) make(residual, T) make(add_bias, T) \
  make(gather, T) make(store_bias, T) make(children, T)
all(float) all(half) all(bfloat)
