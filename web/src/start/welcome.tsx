import { Button } from "@/components/ui/button"
import { useLive } from "@/live"
import { Logo } from "@/parts/logo"
import { useTexts } from "@/texts"

/** The page of somebody who hasn't made a figure yet. */
export function Welcome({ onChoose }: { onChoose: () => void }) {
  const { start, failures } = useTexts()
  const { now, isRemote } = useLive()
  const isPossible = !now || now.ai_model.is_possible
  const { title, how, choose, hint } = isPossible ? start : start.onlyModels
  return (
    <div className="mx-auto max-w-2xl space-y-6">
      <section className="flex flex-col items-center gap-5 rounded-xl border-2 border-dashed border-input/60 px-8 py-12 text-center">
        <Logo className="size-14" />
        <div className="space-y-2">
          <h1 className="text-3xl font-medium text-balance">{title}</h1>
          <p>{how}</p>
        </div>
        <div className="space-y-3">
          <Button size="lg" className="px-6" onClick={onChoose}>
            {choose}
          </Button>
          <p className="text-xs text-muted-foreground">{hint}</p>
        </div>
      </section>
      <div className="mx-auto max-w-lg space-y-2 text-center text-pretty">
        <p className="text-balance">{isPossible ? start.haveModel : failures.not_this_computer}</p>
        <p className="text-muted-foreground">{isRemote ? start.isPrivateThere : start.isPrivate}</p>
      </div>
    </div>
  )
}
