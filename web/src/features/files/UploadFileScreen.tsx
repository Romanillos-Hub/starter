import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { newId } from "@/lib/prefixed-id";
import { useUploadFile } from "./queries";
import { UploadForm } from "./UploadForm";

/** A new file. The id is chosen here (`file_...`), as hub commands expect. */
export function UploadFileScreen({
  cancel,
  onUploaded,
}: {
  cancel: ReactNode;
  onUploaded: (id: string, name: string) => void;
}) {
  const { t } = useTranslation();
  const send = useUploadFile();
  return (
    <>
      <h1 className="font-display text-2xl leading-tight font-bold tracking-display">{t("files.new")}</h1>
      <UploadForm
        submitLabel={t("files.form.upload")}
        cancel={cancel}
        onSubmit={async (file, onProgress, signal) => {
          // A new id on every attempt: one that already exists is never sent twice.
          const id = newId("file");
          await send.mutateAsync({ id, file, onProgress, signal });
          onUploaded(id, file.name);
        }}
      />
    </>
  );
}
