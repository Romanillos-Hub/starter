import { useQuery } from "@tanstack/react-query";
import { LogOutIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { session } from "@/api";
import { LOCALES, type Locale, setLocale } from "@/i18n";
import { initials } from "@/lib/initials";
import { setTheme, THEMES, type Theme, useTheme } from "@/lib/theme";
import { Avatar, AvatarFallback } from "@/ui/avatar";
import { Button } from "@/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/ui/dropdown-menu";
import { meQuery } from "./queries";

/**
 * The person's avatar, opening: who is signed in, language, theme, sign out.
 * Language and theme are remembered in this browser only (there is no
 * account endpoint for them yet).
 */
export function UserMenu() {
  const { t, i18n } = useTranslation();
  const me = useQuery(meQuery);
  const theme = useTheme();

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={<Button variant="ghost" size="icon" className="rounded-full" />}
        aria-label={t("shell.account")}
      >
        <Avatar>
          <AvatarFallback>{me.data ? initials(me.data.email) : ""}</AvatarFallback>
        </Avatar>
      </DropdownMenuTrigger>
      <DropdownMenuContent>
        {me.data && (
          <>
            <DropdownMenuGroup>
              <DropdownMenuLabel>{t("shell.signedInAs")}</DropdownMenuLabel>
              <p className="truncate px-2 pb-2 text-sm font-medium text-text">{me.data.email}</p>
            </DropdownMenuGroup>
            <DropdownMenuSeparator />
          </>
        )}
        <DropdownMenuGroup>
          <DropdownMenuLabel>{t("common.language")}</DropdownMenuLabel>
          <DropdownMenuRadioGroup value={i18n.language} onValueChange={(value) => setLocale(value as Locale)}>
            {LOCALES.map((locale) => (
              <DropdownMenuRadioItem key={locale} value={locale} lang={locale} closeOnClick={false}>
                {t(`shell.languages.${locale}`)}
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuGroup>
          <DropdownMenuLabel>{t("shell.theme")}</DropdownMenuLabel>
          <DropdownMenuRadioGroup value={theme} onValueChange={(value) => setTheme(value as Theme)}>
            {THEMES.map((option) => (
              <DropdownMenuRadioItem key={option} value={option} closeOnClick={false}>
                {t(`shell.themes.${option}`)}
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuItem onClick={() => void session.logout()}>
          <LogOutIcon aria-hidden="true" />
          {t("session.logout")}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
