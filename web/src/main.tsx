import "./app.css";
import "./i18n";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createRouter, RouterProvider } from "@tanstack/react-router";
import { type ComponentType, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { isApiError, session } from "./api";
import { dropFileNoticeOnReload, type FileNotice } from "./features/files/FileNotice";
import { dropNoticeOnReload, type NoteNotice } from "./features/notes/NoteNotice";
import type es from "./i18n/es.json";
import { routeTree } from "./routeTree.gen";

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 30_000,
      // Retry what may work next time (no connection, a server error); a 4xx
      // is an answer, and asking again gets the same one.
      retry: (failures, error) =>
        failures < 2 && isApiError(error) && (error.slug === "network" || error.status >= 500),
    },
  },
});

// Cached answers belong to whoever was logged in. Drop them with the session.
session.subscribe(() => {
  if (session.getState().status === "anonymous") queryClient.clear();
});

dropNoticeOnReload();
dropFileNoticeOnReload();

const router = createRouter({
  routeTree,
  context: { queryClient },
  defaultPreload: "intent",
  // The query cache decides when data is stale; the router only asks it.
  defaultPreloadStaleTime: 0,
});

type Leaves<T, P extends string = ""> = {
  [K in keyof T & string]: T[K] extends string ? `${P}${K}` : Leaves<T[K], `${P}${K}.`>;
}[keyof T & string];

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
  interface StaticDataRouteOption {
    /**
     * This route's step in the breadcrumb: a catalogue key, or a component
     * for a name that comes from data. Routes without one add no step.
     */
    crumb?: Leaves<typeof es> | ComponentType<{ params: Record<string, string | undefined> }>;
  }
  interface HistoryState {
    /** What a command just did, shown once on the page it led to. */
    notice?: NoteNotice;
    /** The same, for files. */
    fileNotice?: FileNotice;
  }
}

const root = document.getElementById("root");
if (!root) throw new Error("index.html has no #root");
createRoot(root).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  </StrictMode>,
);
