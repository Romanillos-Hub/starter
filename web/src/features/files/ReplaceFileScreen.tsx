import { useQuery } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Skeleton } from "@/ui/skeleton";
import { FileLoadFailed } from "./FileScreen";
import { fileQuery, useReplaceFile } from "./queries";
import { UploadForm } from "./UploadForm";

export function ReplaceFileScreen({
  id,
  cancel,
  onReplaced,
}: {
  id: string;
  cancel: ReactNode;
  onReplaced: (name: string) => void;
}) {
  const { t } = useTranslation();
  const file = useQuery(fileQuery(id));
  const replace = useReplaceFile(id);

  if (file.isPending) return <Skeleton className="h-64" />;
  if (file.isError) return <FileLoadFailed error={file.error} onRetry={() => file.refetch()} />;
  return (
    <>
      <div className="flex flex-col gap-2">
        <h1 className="font-display text-2xl leading-tight font-bold tracking-display break-words">
          {t("files.replaceTitle", { name: file.data.name })}
        </h1>
        <p className="text-text-muted">{t("files.replaceHelp")}</p>
      </div>
      <UploadForm
        submitLabel={t("files.form.replace")}
        cancel={cancel}
        onSubmit={async (chosen, onProgress, signal) => {
          await replace.mutateAsync({ file: chosen, onProgress, signal });
          onReplaced(chosen.name);
        }}
      />
    </>
  );
}
