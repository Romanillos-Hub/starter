import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { Membership } from "@/api/organizations";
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
import { useRemoveMember } from "./queries";

/** Removing someone, or leaving: either way their places are released, so the dialog says so. */
export function RemoveMemberDialog({
  membership,
  self,
  onLeft,
}: {
  membership: Membership;
  self: boolean;
  /** After leaving oneself: there is nothing left to see here. */
  onLeft: () => Promise<void>;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [removing, setRemoving] = useState(false);
  const remove = useRemoveMember(membership);
  const words = self ? "leave" : "remove";

  const confirm = async () => {
    setRemoving(true);
    try {
      await remove.mutateAsync();
    } catch {
      setRemoving(false);
      return; // shown in the dialog, which stays open
    }
    if (self) {
      await onLeft();
      remove.forget();
    } else {
      await remove.reload();
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (next) remove.reset();
        setOpen(next);
      }}
    >
      <DialogTrigger render={<Button variant="outline" size="sm" />}>
        {t(`members.${words}.action`)}
      </DialogTrigger>
      <DialogContent closeLabel={t("common.close")}>
        <DialogHeader>
          <DialogTitle className="break-words">
            {t(`members.${words}.title`, { email: membership.email })}
          </DialogTitle>
          <DialogDescription>{t(`members.${words}.body`)}</DialogDescription>
        </DialogHeader>
        {remove.isError && (
          <Alert tone="danger">
            <AlertDescription>{errorMessage(remove.error)}</AlertDescription>
          </Alert>
        )}
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" disabled={removing} />}>
            {t("common.cancel")}
          </DialogClose>
          <Button variant="danger" pending={removing} onClick={confirm}>
            {t(`members.${words}.yes`)}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
