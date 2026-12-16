import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { isApiError } from "@/api";
import { errorMessage, problemMessage } from "@/i18n";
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
import { Field, FieldError, FieldLabel } from "@/ui/field";
import { Textarea } from "@/ui/textarea";
import { REASON, useCancelActivity } from "./queries";

/** Calling an activity off asks why: everyone who signed up will read it. */
export function CancelActivityDialog({ id, title }: { id: string; title: string }) {
  const { t } = useTranslation();
  const field = useId();
  const [open, setOpen] = useState(false);
  const [reason, setReason] = useState("");
  const [missing, setMissing] = useState(false);
  const cancel = useCancelActivity(id);

  const refused = isApiError(cancel.error)
    ? cancel.error.problems.find((problem) => problem.attribute === "reason")
    : undefined;
  const wrong = missing
    ? problemMessage({ slug: "activity-reason-required", params: {} })
    : refused && problemMessage(refused, REASON);

  const confirm = () => {
    setMissing(!reason.trim());
    if (reason.trim()) cancel.mutate(reason, { onSuccess: () => setOpen(false) });
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (next) {
          cancel.reset();
          setMissing(false);
        }
        setOpen(next);
      }}
    >
      <DialogTrigger render={<Button variant="outline" />}>{t("activities.cancel.action")}</DialogTrigger>
      <DialogContent closeLabel={t("common.close")}>
        <DialogHeader>
          <DialogTitle className="break-words">{t("activities.cancel.title", { title })}</DialogTitle>
          <DialogDescription>{t("activities.cancel.body")}</DialogDescription>
        </DialogHeader>
        {cancel.isError && !refused && (
          <Alert tone="danger">
            <AlertDescription>{errorMessage(cancel.error)}</AlertDescription>
          </Alert>
        )}
        <Field invalid={!!wrong}>
          <FieldLabel htmlFor={field}>{t("activities.cancel.reason")}</FieldLabel>
          <Textarea
            id={field}
            value={reason}
            disabled={cancel.isPending}
            onChange={(event) => setReason(event.target.value)}
            aria-invalid={!!wrong}
            aria-describedby={wrong ? `${field}-error` : undefined}
          />
          <FieldError id={`${field}-error`}>{wrong}</FieldError>
        </Field>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" disabled={cancel.isPending} />}>
            {t("activities.cancel.no")}
          </DialogClose>
          <Button variant="danger" pending={cancel.isPending} onClick={confirm}>
            {t("activities.cancel.yes")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
