import { createFileRoute } from "@tanstack/react-router";
import { NotesScreen } from "@/features/notes/NotesScreen";

// A route file only connects a URL to a screen. The screen lives in its feature.
export const Route = createFileRoute("/app/notes/")({ component: NotesScreen });
