import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { UploadIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { errorMessage } from "@/i18n";
import { formatBytes, formatDateTime } from "@/lib/format";
import { Alert, AlertDescription, AlertTitle } from "@/ui/alert";
import { Button, buttonVariants } from "@/ui/button";
import { Skeleton } from "@/ui/skeleton";
import { FileKindIcon } from "./FileKindIcon";
import { FileNoticeAlert } from "./FileNotice";
import { filesQuery, kindOf, type StoredFile } from "./queries";

/** The list: loading, failed, empty and present. */
export function FilesScreen() {
  const { t } = useTranslation();
  const files = useQuery(filesQuery);
  const upload = (
    <Link to="/app/files/new" className={buttonVariants()}>
      <UploadIcon aria-hidden="true" />
      {t("files.new")}
    </Link>
  );

  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-4">
        <h1 className="font-display text-2xl leading-tight font-bold tracking-display">{t("files.title")}</h1>
        {files.isSuccess && files.data.length > 0 && upload}
      </div>
      <FileNoticeAlert />
      <section aria-label={t("files.title")} aria-busy={files.isPending}>
        {files.isPending && (
          <div className="flex flex-col gap-2">
            <span className="sr-only" role="status">
              {t("files.loading")}
            </span>
            <Skeleton className="h-16" />
            <Skeleton className="h-16" />
            <Skeleton className="h-16" />
          </div>
        )}
        {files.isError && (
          <Alert tone="danger">
            <AlertTitle>{t("files.loadError")}</AlertTitle>
            <AlertDescription className="flex flex-col items-start gap-3">
              {errorMessage(files.error)}
              <Button variant="outline" size="sm" onClick={() => files.refetch()}>
                {t("common.retry")}
              </Button>
            </AlertDescription>
          </Alert>
        )}
        {files.isSuccess && files.data.length === 0 && (
          <div className="flex flex-col items-center gap-4 rounded-lg border border-dashed border-border-strong p-8 text-center">
            <div>
              <p className="font-medium">{t("files.empty.title")}</p>
              <p className="text-sm text-text-muted">{t("files.empty.body")}</p>
            </div>
            {upload}
          </div>
        )}
        {files.isSuccess && files.data.length > 0 && (
          <ul className="flex flex-col gap-2">
            {files.data.map((file) => (
              <FileRow key={file.id} file={file} />
            ))}
          </ul>
        )}
      </section>
    </>
  );
}

function FileRow({ file }: { file: StoredFile }) {
  const { t, i18n } = useTranslation();
  return (
    <li>
      <Link
        to="/app/files/$id"
        params={{ id: file.id }}
        className="flex min-w-0 items-center gap-3 rounded-lg border bg-surface px-4 py-3 transition-colors duration-fast hover:border-border-strong focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
      >
        <FileKindIcon contentType={file.contentType} className="size-6 shrink-0 text-text-muted" />
        <span className="flex min-w-0 flex-col gap-1">
          <span className="truncate font-medium">{file.name}</span>
          <span className="text-xs text-text-muted">
            {t("files.summary", {
              kind: t(`files.kinds.${kindOf(file.contentType)}`),
              size: formatBytes(file.size, i18n.language),
            })}
            {" · "}
            {t("files.updated", { date: formatDateTime(file.updatedAt, i18n.language) })}
          </span>
        </span>
      </Link>
    </li>
  );
}
