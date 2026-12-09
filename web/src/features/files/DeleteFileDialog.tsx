import { TrashIcon } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { errorMessage } from "@/i18n";
import { Alert, AlertDescription } from "@/ui/alert";
import { Button } from "@/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@/ui/dialog";
import { useDeleteFile } from "./queries";

/** Deleting cannot be undone, so the dialog names the file and says so. */
export function DeleteFileDialog({
  id,
  name,
  onDeleted,
}: {
  id: string;
  name: string;
  onDeleted: (name: string) => Promise<void>;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  // Busy from the click until the list is on screen, not just until the
  // request answers.
  const [deleting, setDeleting] = useState(false);
  const remove = useDeleteFile(id);

  const onOpenChange = (next: boolean) => {
    if (next) remove.reset();
    setOpen(next);
  };

  const confirm = async () => {
    setDeleting(true);
    try {
      await remove.mutateAsync();
    } catch {
      setDeleting(false);
      return; // shown in the dialog, which stays open
    }
    await onDeleted(name);
    remove.forget();
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogTrigger render={<Button variant="outline" />}>
        <TrashIcon aria-hidden="true" />
        {t("files.delete.action")}
      </DialogTrigger>
      <DialogContent closeLabel={t("common.close")}>
        <DialogHeader>
          <DialogTitle className="break-words">{t("files.delete.title", { name })}</DialogTitle>
          <DialogDescription>{t("files.delete.body")}</DialogDescription>
        </DialogHeader>
        {remove.isError && (
          <Alert tone="danger">
            <AlertDescription>{errorMessage(remove.error)}</AlertDescription>
          </Alert>
        )}
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" disabled={deleting} />}>
            {t("common.cancel")}
          </DialogClose>
          <Button variant="danger" pending={deleting} onClick={confirm}>
            {deleting ? t("common.deleting") : t("files.delete.yes")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
