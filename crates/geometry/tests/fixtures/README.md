# Reference results

`voxel.npz` holds what SciPy 1.18.1 and scikit-image 0.26.0 (with NumPy 2.5.5) make of two small made-up grids. `tests/voxel.rs` expects the same from our own functions. The arrays are ordered `[z][y][x]`, as in `Grid`.

Each grid has a folder, with its set cells in `cells`:

- `noise`: random cells, few at one end and many at the other.
- `body`: the shell of an animal on four legs, made of ellipsoids, without an underside and with some cells missing.

| Array | Made with |
| --- | --- |
| `distance` | `distance_transform_edt(~cells)`, squared and rounded |
| `filled` | `binary_fill_holes` |
| `parts_faces`, `parts_all`, `parts_in_layers` | `label` with the 6 neighbours, all 26, and the 4 within the layer |
| `enclosed` | NumPy, walking away from every cell in each of the 26 directions: how many of them cross an odd number of surfaces |
| `blurred` | `gaussian_filter(enclosed > 13, sigma, mode="nearest")` with sigma 1.5 for `noise` and 0.6 for `body`, in 32 bits |
| `points`, `triangles` | `marching_cubes(blurred, 0.5)`, for `body`: the points as x, y, z, and the number of triangles |
