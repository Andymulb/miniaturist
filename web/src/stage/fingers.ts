interface Point {
  x: number
  y: number
}

/** What two fingers have done since the last time: moved everything along, and zoomed at the point between them. */
export interface Pinch extends Point {
  right: number
  down: number
  /** 2 for twice as large. */
  by: number
}

/** The fingers on a picture. One of them turns or paints, two of them move it and zoom. */
export class Fingers {
  private at = new Map<number, Point>()

  /** Returns how many there are now. */
  set(id: number, at: Point): number {
    this.at.set(id, at)
    return this.at.size
  }

  delete(id: number) {
    this.at.delete(id)
  }

  /** Null unless this is one of two fingers. */
  move(id: number, to: Point): Pinch | null {
    if (this.at.size !== 2 || !this.at.has(id)) return null
    const before = this.pair()
    this.at.set(id, to)
    const now = this.pair()
    return { x: now.x, y: now.y, right: now.x - before.x, down: now.y - before.y, by: now.apart / before.apart }
  }

  private pair() {
    const [a, b] = [...this.at.values()]
    return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, apart: Math.max(Math.hypot(a.x - b.x, a.y - b.y), 1) }
  }
}
