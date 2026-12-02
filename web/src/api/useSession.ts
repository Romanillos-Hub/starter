import { useSyncExternalStore } from "react";
import { session } from "./browser-session";
import type { SessionState } from "./session";

/** The login state, re-rendering when it changes in this tab or another. */
export function useSession(): SessionState {
  return useSyncExternalStore(session.subscribe, session.getState);
}
