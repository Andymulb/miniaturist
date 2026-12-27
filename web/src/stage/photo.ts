import type { Grey } from "./outline"

/** Reads a cut-out as the engine sends it, a grey PNG. */
export async function readGrey(picture: Blob): Promise<Grey> {
  const image = await createImageBitmap(picture)
  const { width, height } = image
  const context = new OffscreenCanvas(width, height).getContext("2d", { willReadFrequently: true })!
  context.drawImage(image, 0, 0)
  image.close()
  const { data } = context.getImageData(0, 0, width, height)
  const values = new Uint8Array(width * height)
  for (let i = 0; i < values.length; i++) values[i] = data[4 * i]
  return { width, height, values }
}
