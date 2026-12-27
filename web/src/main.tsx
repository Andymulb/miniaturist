import { StrictMode } from "react"
import { createRoot } from "react-dom/client"

import "./index.css"
import { addressOf, parseAddress } from "./address"
import { enter } from "./api"
import { App } from "./app"
import { follow } from "./live"

/** The browser keeps the key for one address only, and the engine opens this one. */
if (import.meta.env.PROD && location.hostname === "localhost") location.hostname = "127.0.0.1"
else void begin()

async function begin() {
  const { ticket, work } = parseAddress(location.hash)
  if (ticket) {
    // It works only once, so nobody should find it in the address.
    history.replaceState(null, "", work ? `#work=${work}` : addressOf())
    await enter(ticket).catch(() => {})
  }
  // Somebody opens another address of the engine in this tab.
  window.addEventListener("hashchange", () => parseAddress(location.hash).ticket && location.reload())
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  )
  void follow()
}
