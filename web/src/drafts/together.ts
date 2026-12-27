import type { Eye, Stage } from "@/stage"

/** Stages that turn together, so that one sees the same side of all. Each keeps its own distance and middle. */
export class Together {
  private stages = new Set<Pick<Stage, "turnTo" | "onTurn">>()
  private side?: Pick<Eye, "turn" | "tilt">

  /** Takes in a stage that shows something already. Returns how to let it go. */
  join(stage: Pick<Stage, "turnTo" | "onTurn">): () => void {
    this.stages.add(stage)
    if (this.side) stage.turnTo(this.side)
    stage.onTurn = ({ turn, tilt }) => {
      this.side = { turn, tilt }
      for (const other of this.stages) if (other !== stage) other.turnTo(this.side)
    }
    return () => {
      this.stages.delete(stage)
      stage.onTurn = undefined
    }
  }
}
