import { Button } from "@/components/ui/button"
import { usePicture } from "@/pictures"
import { useBench } from "@/project/bench"
import { Foot, StepBody } from "@/project/foot"
import { useTexts } from "@/texts"
import { uprightWith } from "./upright"

/** A figure lies on its side or stands on its head: the person turns the raw model until it is right. */
export function TurnUp() {
  const { facts, stage, change, turnUp } = useBench()
  const { files } = useTexts()
  const [photo] = facts.photos
  const picture = usePicture(photo ? `${facts.project}/photos/${photo.id}` : null)
  const isRight = async () => {
    const input = uprightWith(stage!.up(), facts)
    turnUp(false)
    if (input) await change("change_settings", input)
  }
  return (
    <>
      <StepBody className="space-y-4">
        <p className="text-pretty">{files.whichSideHow}</p>
        {picture && (
          <figure>
            <img src={picture} alt="" className="max-h-64 rounded-md" />
            <figcaption className="mt-1.5 text-xs text-muted-foreground">{files.inPhoto}</figcaption>
          </figure>
        )}
      </StepBody>
      <Foot>
        <Button size="lg" className="w-full" disabled={!stage} onClick={isRight}>
          {files.upright}
        </Button>
        <Button variant="ghost" className="w-full" onClick={() => turnUp(false)}>
          {files.leaveAsItWas}
        </Button>
      </Foot>
    </>
  )
}
