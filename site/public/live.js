// Before the first picture: whether this browser can show the example in 3D. If not, the page tells it with pictures.
if (window.WebGL2RenderingContext && window.DecompressionStream && window.ResizeObserver) {
  document.documentElement.classList.add("live")
}
