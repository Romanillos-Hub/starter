import { createFileRoute } from "@tanstack/react-router";
import { FilesScreen } from "@/features/files/FilesScreen";

export const Route = createFileRoute("/app/files/")({ component: FilesScreen });
