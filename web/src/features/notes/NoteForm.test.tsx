import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, expect, test, vi } from "vitest";
import { ApiError } from "@/api";
import i18n from "@/i18n";
import { NoteForm } from "./NoteForm";

beforeAll(() => i18n.changeLanguage("es"));

function renderForm(onSubmit = vi.fn(async () => {})) {
  render(<NoteForm submitLabel="Guardar la nota" onSubmit={onSubmit} cancel={null} />);
  return { user: userEvent.setup(), onSubmit };
}

test("a blank title is stopped before any request, with the server's own sentence", async () => {
  const { user, onSubmit } = renderForm();
  await user.type(screen.getByLabelText("Título"), "   ");
  await user.click(screen.getByRole("button", { name: "Guardar la nota" }));

  expect(await screen.findByRole("alert")).toHaveTextContent("Escribe un título.");
  expect(screen.getByLabelText("Título")).toHaveAttribute("aria-invalid", "true");
  expect(onSubmit).not.toHaveBeenCalled();
});

test("the contract's limits are checked here too", async () => {
  const { user, onSubmit } = renderForm();
  await user.click(screen.getByLabelText("Título"));
  await user.paste("x".repeat(121));
  await user.click(screen.getByRole("button", { name: "Guardar la nota" }));

  expect(await screen.findByRole("alert")).toHaveTextContent("El título puede tener hasta 120 caracteres.");
  expect(onSubmit).not.toHaveBeenCalled();
});

test("what is sent is trimmed", async () => {
  const { user, onSubmit } = renderForm();
  await user.type(screen.getByLabelText("Título"), "  La compra  ");
  await user.type(screen.getByLabelText("Texto"), "Pan");
  await user.click(screen.getByRole("button", { name: "Guardar la nota" }));
  expect(onSubmit).toHaveBeenCalledWith({ title: "La compra", body: "Pan" });
});

test("each thing the server refuses lands on its field, with the server's numbers", async () => {
  const { user } = renderForm(
    vi.fn(async () => {
      throw new ApiError(400, [
        { slug: "note-title-too-long", params: { max: 3 }, attribute: "title" },
        { slug: "note-body-too-long", params: { max: 500 }, attribute: "body" },
      ]);
    }),
  );
  await user.type(screen.getByLabelText("Título"), "Larga");
  await user.click(screen.getByRole("button", { name: "Guardar la nota" }));

  const [title, body] = await screen.findAllByRole("alert");
  expect(title).toHaveTextContent("El título puede tener hasta 3 caracteres.");
  expect(body).toHaveTextContent("El texto puede tener hasta 500 caracteres.");
  expect(screen.getByLabelText("Título")).toHaveAttribute("aria-invalid", "true");
  expect(screen.getByLabelText("Texto")).toHaveAttribute("aria-invalid", "true");
});

test("a refusal about no field goes above the form", async () => {
  const { user } = renderForm(
    vi.fn(async () => {
      throw new ApiError(409, "note-already-exists");
    }),
  );
  await user.type(screen.getByLabelText("Título"), "Otra");
  await user.click(screen.getByRole("button", { name: "Guardar la nota" }));

  expect(await screen.findByRole("alert")).toHaveTextContent("Ya hay una nota con ese identificador.");
  expect(screen.getByLabelText("Título")).toHaveAttribute("aria-invalid", "false");
});
