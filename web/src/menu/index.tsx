import { MenuIcon } from "lucide-react"
import { useId, useState } from "react"

import { setFullControl, setNetwork } from "@/api"
import { Button, buttonVariants } from "@/components/ui/button"
import { Collapsible, CollapsibleContent } from "@/components/ui/collapsible"
import { Field, FieldContent, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Popover, PopoverContent, PopoverTitle, PopoverTrigger } from "@/components/ui/popover"
import { Switch } from "@/components/ui/switch"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { failureWords, refusedBy, type Refused } from "@/failures"
import { useLive } from "@/live"
import { Command } from "@/parts/command"
import { FoldTitle } from "@/parts/fold"
import { Trouble } from "@/parts/trouble"
import { LANGUAGE_NAMES, speak, useTexts, type Language } from "@/texts"

/** The small menu at the upper right: whatever isn't about one figure. */
export function Menu() {
  const { language, common } = useTexts()
  const { menu } = common
  const [isOpen, setOpen] = useState(false)
  const { isRemote } = useLive()
  return (
    <Popover open={isOpen} onOpenChange={setOpen}>
      <PopoverTrigger render={<Button variant="ghost" size="icon" aria-label={menu.title} />}>
        <MenuIcon />
      </PopoverTrigger>
      <PopoverContent
        align="end"
        className="max-h-(--available-height) w-md gap-4 overflow-y-auto p-4 max-w-[calc(100vw-1rem)]"
      >
        <PopoverTitle className="sr-only">{menu.title}</PopoverTitle>
        <div className="flex items-center justify-between">
          <span className="font-medium">{menu.language}</span>
          <ToggleGroup
            aria-label={menu.language}
            variant="outline"
            size="sm"
            value={[language]}
            onValueChange={([language]) => language && speak(language as Language)}
          >
            {Object.entries(LANGUAGE_NAMES).map(([code, name]) => (
              <ToggleGroupItem key={code} value={code} lang={code} className="aria-pressed:bg-accent">
                {name}
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
        </div>
        {!isRemote && <ThisComputer />}
        <div className="-mb-1 border-t pt-2">
          {/* The same text as "miniaturist licences" prints. */}
          <a
            href="/licences.txt"
            target="_blank"
            rel="noreferrer"
            className={buttonVariants({ variant: "ghost", className: "-mx-2.5" })}
            onClick={() => setOpen(false)}
          >
            {menu.licences}
          </a>
          <p className="pt-1.5 text-xs text-muted-foreground">{menu.version(APP_VERSION)}</p>
        </div>
      </PopoverContent>
    </Popover>
  )
}

/** What is about the computer with the program. Whoever sits at another one can't change it. */
function ThisComputer() {
  const t = useTexts()
  const { menu } = t.common
  const { now } = useLive()
  const [refused, setRefused] = useState<Refused | null>(null)
  const turn = (change: (isOn: boolean) => Promise<unknown>) => (isOn: boolean) => {
    setRefused(null)
    void change(isOn).catch((error: unknown) => setRefused(refusedBy(error)))
  }
  const network = now?.network
  return (
    <>
      <Turn
        title={menu.fullControl}
        what={menu.fullControlWhat}
        isOn={!!now?.full_control}
        onTurn={turn(setFullControl)}
      />
      <Turn title={menu.network} what={menu.networkWhat} isOn={!!network} onTurn={turn(setNetwork)} />
      {network && (
        <div className="space-y-2 [&>p]:text-xs [&>p]:text-muted-foreground">
          <p>{menu.networkAddress}</p>
          {network.address ? (
            <Command>{network.address}</Command>
          ) : (
            <p className="text-foreground!">{menu.networkNone}</p>
          )}
          <p>{menu.networkPassword}</p>
          <Command>{network.password}</Command>
          <p>{menu.networkNote}</p>
        </div>
      )}
      {refused && <Trouble onClose={() => setRefused(null)}>{failureWords(refused, t)}</Trouble>}
      {/* The page changes nothing itself: settings of other programs are the person's own. */}
      <Collapsible className="border-t pt-3">
        <FoldTitle>{menu.connect}</FoldTitle>
        <CollapsibleContent className="space-y-2.5 pt-2">
          <p className="text-xs text-muted-foreground">{menu.connectHow}</p>
          <Command>miniaturist connect claude</Command>
          <Command>miniaturist connect codex</Command>
        </CollapsibleContent>
      </Collapsible>
    </>
  )
}

interface TurnProps {
  title: string
  what: string
  /** The news say at once how it is now, so the switch never shows anything else. */
  isOn: boolean
  onTurn: (isOn: boolean) => void
}

function Turn({ title, what, isOn, onTurn }: TurnProps) {
  const id = useId()
  return (
    <Field orientation="horizontal">
      <FieldContent>
        <FieldLabel htmlFor={id}>{title}</FieldLabel>
        <FieldDescription className="text-xs">{what}</FieldDescription>
      </FieldContent>
      <Switch id={id} checked={isOn} onCheckedChange={onTurn} />
    </Field>
  )
}
