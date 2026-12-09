import { FileIcon } from "lucide-react";
import { type FormEvent, type ReactNode, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { errorMessage } from "@/i18n";
import { formatBytes } from "@/lib/format";
import { Button } from "@/ui/button";
import { Field, FieldError } from "@/ui/field";
import { FileDrop } from "@/ui/file-drop";
import { Progress } from "@/ui/progress";
import { MAX_BYTES, MAX_MB } from "./queries";

export type Send = (
  file: File,
  onProgress: (sent: number, total: number) => void,
  signal: AbortSignal,
) => Promise<void>;

/**
 * Choose one file (drop it or pick it), then send it with a progress bar.
 * Size and emptiness are checked here first, to spare a pointless upload;
 * the server checks again and decides the type. Leaving the page while it
 * sends cancels the upload.
 */
export function UploadForm({
  submitLabel,
  cancel,
  onSubmit,
}: {
  submitLabel: string;
  cancel: ReactNode;
  onSubmit: Send;
}) {
  const { t, i18n } = useTranslation();
  const id = useId();
  const [file, setFile] = useState<File | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [progress, setProgress] = useState<{ sent: number; total: number } | null>(null);
  const controller = useRef<AbortController | null>(null);
  useEffect(() => () => controller.current?.abort(), []);

  const size = (bytes: number) => formatBytes(bytes, i18n.language);

  const choose = (files: File[]) => {
    const chosen = files[0] ?? null;
    setFile(chosen);
    setProblem(null);
    if (chosen && chosen.size > MAX_BYTES)
      setProblem(t("files.form.tooLarge", { size: size(chosen.size), maxMb: MAX_MB }));
    else if (chosen && chosen.size === 0) setProblem(t("files.form.empty"));
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!file) {
      setProblem(t("files.form.required"));
      return;
    }
    if (problem) return;
    controller.current = new AbortController();
    setProgress({ sent: 0, total: file.size });
    try {
      await onSubmit(file, (sent, total) => setProgress({ sent, total }), controller.current.signal);
    } catch (error) {
      if (error instanceof DOMException && error.name === "AbortError") return;
      setProgress(null);
      setProblem(errorMessage(error));
    }
  };

  const sending = progress !== null;
  const percent = progress && progress.total > 0 ? Math.round((progress.sent / progress.total) * 100) : 0;
  return (
    <form onSubmit={submit} noValidate className="flex flex-col gap-6">
      <Field invalid={Boolean(problem)}>
        <FileDrop
          id={`${id}-file`}
          label={t("files.form.drop")}
          hint={t("files.form.hint", { maxMb: MAX_MB })}
          buttonLabel={t("files.form.choose")}
          onFiles={choose}
          disabled={sending}
          invalid={Boolean(problem)}
        />
        {file && (
          <p className="flex min-w-0 items-center gap-2 text-sm">
            <FileIcon aria-hidden="true" className="size-4 shrink-0 text-text-muted" />
            <span className="sr-only">{t("files.form.chosen")}: </span>
            <span className="truncate font-medium">{file.name}</span>
            <span className="shrink-0 text-text-muted">{size(file.size)}</span>
          </p>
        )}
        <FieldError>{problem}</FieldError>
      </Field>
      {progress && file && (
        <div className="flex flex-col gap-2" role="status">
          <p className="text-sm font-medium">{t("files.form.uploading", { name: file.name })}</p>
          <Progress label={t("files.form.uploading", { name: file.name })} value={percent} />
          <p className="text-xs text-text-muted">
            {t("files.form.progress", { percent, size: size(progress.total) })}
          </p>
        </div>
      )}
      <div className="flex flex-wrap gap-2">
        <Button type="submit" pending={sending}>
          {submitLabel}
        </Button>
        {cancel}
      </div>
    </form>
  );
}
