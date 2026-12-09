import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { DownloadIcon, ExternalLinkIcon, RefreshCwIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { isApiError } from "@/api";
import { errorMessage } from "@/i18n";
import { formatBytes, formatDateTime } from "@/lib/format";
import { Alert, AlertDescription, AlertTitle } from "@/ui/alert";
import { Button, buttonVariants } from "@/ui/button";
import { Skeleton } from "@/ui/skeleton";
import { DeleteFileDialog } from "./DeleteFileDialog";
import { FileKindIcon } from "./FileKindIcon";
import { FileNotFound } from "./FileNotFound";
import { FileNoticeAlert } from "./FileNotice";
import { type FileLinks, fileLinksQuery, fileQuery, fileTextQuery, kindOf, type StoredFile } from "./queries";

/**
 * One file: what it is, a preview when the browser can show it, and what
 * can be done with it. Download and view are plain links to short-lived
 * signed URLs on this origin (asked again before they expire), so the
 * browser fetches the bytes itself, with no token and no script.
 */
export function FileScreen({ id, onDeleted }: { id: string; onDeleted: (name: string) => Promise<void> }) {
  const { t, i18n } = useTranslation();
  const file = useQuery(fileQuery(id));
  const links = useQuery(fileLinksQuery(id));

  if (file.isPending) return <Skeleton className="h-64" />;
  if (file.isError) return <FileLoadFailed error={file.error} onRetry={() => file.refetch()} />;
  const { name, contentType, size, uploadedAt, updatedAt } = file.data;
  const kind = kindOf(contentType);
  return (
    <article className="flex flex-col gap-6">
      <FileNoticeAlert />
      <header className="flex flex-col gap-3">
        <h1 className="flex min-w-0 items-center gap-3 font-display text-2xl leading-tight font-bold tracking-display">
          <FileKindIcon contentType={contentType} className="size-7 shrink-0 text-text-muted" />
          <span className="min-w-0 break-words">{name}</span>
        </h1>
        <div className="flex flex-wrap gap-2">
          {links.data && (
            <a href={links.data.download} download={name} className={buttonVariants()}>
              <DownloadIcon aria-hidden="true" />
              {t("files.download")}
            </a>
          )}
          {links.data?.view && (
            <a
              href={links.data.view}
              target="_blank"
              rel="noopener noreferrer"
              className={buttonVariants({ variant: "outline" })}
            >
              <ExternalLinkIcon aria-hidden="true" />
              {t("files.view")}
            </a>
          )}
          <Link
            to="/app/files/$id/replace"
            params={{ id }}
            className={buttonVariants({ variant: "outline" })}
          >
            <RefreshCwIcon aria-hidden="true" />
            {t("files.replace")}
          </Link>
          <DeleteFileDialog id={id} name={name} onDeleted={onDeleted} />
        </div>
      </header>
      <dl
        aria-label={t("files.details.label")}
        className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 rounded-lg border bg-surface p-4 text-sm"
      >
        <dt className="text-text-muted">{t("files.details.kind")}</dt>
        <dd>
          {t(`files.kinds.${kind}`)} <span className="text-text-muted">({contentType})</span>
        </dd>
        <dt className="text-text-muted">{t("files.details.size")}</dt>
        <dd>{formatBytes(size, i18n.language)}</dd>
        <dt className="text-text-muted">{t("files.details.uploaded")}</dt>
        <dd>{formatDateTime(uploadedAt, i18n.language)}</dd>
        {updatedAt !== uploadedAt && (
          <>
            <dt className="text-text-muted">{t("files.details.updated")}</dt>
            <dd>{formatDateTime(updatedAt, i18n.language)}</dd>
          </>
        )}
      </dl>
      <section aria-label={t("files.preview.label")} className="flex flex-col gap-2">
        {links.isPending && <Skeleton className="h-48" />}
        {links.isError && (
          <Alert tone="danger">
            <AlertTitle>{t("files.preview.linksError")}</AlertTitle>
            <AlertDescription className="flex flex-col items-start gap-3">
              {errorMessage(links.error)}
              <Button variant="outline" size="sm" onClick={() => links.refetch()}>
                {t("common.retry")}
              </Button>
            </AlertDescription>
          </Alert>
        )}
        {links.data && <Preview file={file.data} links={links.data} />}
      </section>
    </article>
  );
}

/**
 * Images in an `<img>`, text read and shown as text (never as a page), PDFs
 * in their own tab. Anything else is only downloaded.
 */
function Preview({ file, links }: { file: StoredFile; links: FileLinks }) {
  const { t } = useTranslation();
  const kind = kindOf(file.contentType);
  if (!links.view || kind === "other") return <p className="text-text-muted">{t("files.preview.none")}</p>;
  if (kind === "image")
    return (
      <img
        src={links.view}
        alt={t("files.preview.image", { name: file.name })}
        className="max-h-[32rem] w-auto max-w-full self-start rounded-lg border bg-surface object-contain"
      />
    );
  if (kind === "text") return <TextPreview file={file} view={links.view} />;
  return <p className="text-text-muted">{t("files.preview.pdf")}</p>;
}

function TextPreview({ file, view }: { file: StoredFile; view: string }) {
  const { t } = useTranslation();
  const text = useQuery(fileTextQuery(file, view));
  if (text.isPending) return <Skeleton className="h-48" />;
  if (text.isError) return <p className="text-text-muted">{t("files.preview.none")}</p>;
  return (
    <figure className="flex flex-col gap-2">
      <figcaption className="sr-only">{t("files.preview.text", { name: file.name })}</figcaption>
      <pre className="max-h-96 overflow-auto rounded-lg border bg-surface p-4 font-mono text-sm whitespace-pre-wrap break-words">
        {text.data.text}
      </pre>
      {text.data.cut && <p className="text-xs text-text-muted">{t("files.preview.cut")}</p>}
    </figure>
  );
}

/** A file that could not be loaded: not found in the shell, or a failure with retry. */
export function FileLoadFailed({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  const { t } = useTranslation();
  if (isApiError(error) && error.status === 404) return <FileNotFound />;
  return (
    <Alert tone="danger">
      <AlertTitle>{t("failed.title")}</AlertTitle>
      <AlertDescription className="flex flex-col items-start gap-3">
        {errorMessage(error)}
        <Button variant="outline" size="sm" onClick={onRetry}>
          {t("common.retry")}
        </Button>
      </AlertDescription>
    </Alert>
  );
}
