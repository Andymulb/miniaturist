// Before the first picture: whether this browser can show the example in 3D. If not, the page tells it with pictures.
if (window.WebGL2RenderingContext && window.DecompressionStream && window.ResizeObserver) {
  document.documentElement.classList.add("live")
}
// Miniaturist can't be installed on a phone or a tablet, so the page offers to send its link. An iPad calls itself a Mac, but no Mac has a touch screen.
if (/iPhone|iPad|Android/.test(navigator.userAgent) || (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1)) {
  document.documentElement.classList.add("phone")
}
