import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, expect, test, vi } from "vitest";
import { ApiError } from "@/api";
import i18n from "@/i18n";
import { RouteError } from "./RouteError";

beforeAll(() => i18n.changeLanguage("es"));

test("403 is the not-allowed page: a way home and nothing to retry", () => {
  render(
    <RouteError
      error={new ApiError(403, "booking-forbidden")}
      onRetry={vi.fn()}
      home={<a href="/">Inicio</a>}
    />,
  );
  expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("No tienes acceso a esta página");
  expect(screen.getByRole("link", { name: "Inicio" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Reintentar" })).toBeNull();
});

test("any other failure says what failed and offers to retry", async () => {
  const retry = vi.fn();
  render(<RouteError error={new ApiError(0, "network")} onRetry={retry} home={null} />);
  expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Algo ha fallado");
  expect(screen.getByText(/No he podido conectar/)).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Reintentar" }));
  expect(retry).toHaveBeenCalledOnce();
});

test("a crash that is not an API error never shows its own text", () => {
  render(<RouteError error={new TypeError("x is undefined")} onRetry={vi.fn()} home={null} />);
  expect(screen.queryByText(/undefined/)).toBeNull();
  expect(screen.getByText("Ha pasado algo que no esperaba. Prueba de nuevo.")).toBeInTheDocument();
});
