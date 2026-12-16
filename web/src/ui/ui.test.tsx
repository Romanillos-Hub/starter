// @vitest-environment node
//
// The design system must render with no browser at all: that is how the
// design canvas draws it (design-system-canvas renders real components to
// static HTML), and it proves the kit reaches for no window, no session and
// no translations. Screens on the canvas and screens in the app are then the
// same components with the same classes.
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";
import { Alert, AlertDescription, AlertTitle } from "./alert";
import { Avatar, AvatarFallback } from "./avatar";
import { Badge } from "./badge";
import { BrandSymbol } from "./brand-mark.gen";
import {
  Breadcrumb,
  BreadcrumbItem,
  BreadcrumbLink,
  BreadcrumbList,
  BreadcrumbPage,
  BreadcrumbSeparator,
} from "./breadcrumb";
import { Button, buttonVariants } from "./button";
import { Card, CardContent, CardHeader, CardTitle } from "./card";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "./dropdown-menu";
import { Field, FieldDescription, FieldError, FieldLabel } from "./field";
import { FileDrop } from "./file-drop";
import { Input } from "./input";
import { NativeSelect } from "./native-select";
import { NavList, navLinkVariants } from "./nav";
import { PageMessage } from "./page-message";
import { PagedList } from "./paged-list";
import { Progress } from "./progress";
import { Separator } from "./separator";
import { Sheet, SheetContent, SheetTitle, SheetTrigger } from "./sheet";
import { Skeleton } from "./skeleton";
import { Textarea } from "./textarea";

test("there is no document here", () => {
  expect(typeof document).toBe("undefined");
});

test("a composed screen renders to static HTML", () => {
  const html = renderToStaticMarkup(
    <Card>
      <CardHeader>
        <CardTitle as="h1">Pedir plazas</CardTitle>
      </CardHeader>
      <CardContent>
        <Alert tone="danger">
          <AlertTitle>No he podido guardar</AlertTitle>
          <AlertDescription>Prueba de nuevo.</AlertDescription>
        </Alert>
        <Field invalid>
          <FieldLabel htmlFor="seats">Plazas</FieldLabel>
          <Input id="seats" type="number" aria-invalid />
          <FieldDescription>Entre 1 y 8.</FieldDescription>
          <FieldError>Elige entre 1 y 8 plazas.</FieldError>
        </Field>
        <Badge tone="warning">Pendiente</Badge>
        <Skeleton className="h-16" />
        <Button variant="secondary" size="sm">
          Pedir reserva
        </Button>
      </CardContent>
    </Card>,
  );

  expect(html).toContain('<h1 data-slot="card-title"');
  expect(html).toContain('role="alert"');
  expect(html).toContain('<label data-slot="field-label" for="seats"');
  expect(html).toContain('data-slot="button"');
  // Every part carries its name, which the canvas uses to label regions.
  for (const slot of ["card", "alert", "field", "input", "badge", "skeleton", "button"]) {
    expect(html, slot).toContain(`data-slot="${slot}"`);
  }
});

test("variants are brand roles", () => {
  expect(renderToStaticMarkup(<Button>x</Button>)).toContain("bg-primary text-on-primary");
  expect(renderToStaticMarkup(<Button variant="danger">x</Button>)).toContain("bg-danger text-on-danger");
  expect(renderToStaticMarkup(<Badge tone="success">x</Badge>)).toContain("bg-success-subtle");
  expect(renderToStaticMarkup(<Button>x</Button>)).toContain("h-control");
});

test("a pending button is disabled, busy and shows a spinner; a ready one is not", () => {
  const pending = renderToStaticMarkup(<Button pending>Entrando…</Button>);
  expect(pending).toContain("disabled");
  expect(pending).toContain('aria-busy="true"');
  expect(pending).toContain("animate-spin");
  expect(pending).toContain("Entrando…");
  const ready = renderToStaticMarkup(<Button>Entrar</Button>);
  expect(ready).not.toContain("aria-busy");
  expect(ready).not.toContain("animate-spin");
});

test("a variant's classes never carry two border colours (links get them without cn's merging)", () => {
  for (const variant of ["primary", "secondary", "outline", "ghost", "danger", "link"] as const) {
    const colours = buttonVariants({ variant })
      .split(" ")
      .filter((c) => /^border-(?![xytblrse]-|\d)[a-z]/.test(c));
    expect(colours, variant).toHaveLength(1);
  }
});

test("the shell's parts render to static HTML, closed menus and sheets included", () => {
  const html = renderToStaticMarkup(
    <div>
      <BrandSymbol className="size-8 [--rh-star:var(--color-accent)]" />
      <NavList>
        <li>
          <a href="/app/notes" aria-current="page" className={navLinkVariants()}>
            Notas
          </a>
        </li>
      </NavList>
      <Breadcrumb label="Ruta">
        <BreadcrumbList>
          <BreadcrumbItem>
            <BreadcrumbLink href="/app">Inicio</BreadcrumbLink>
          </BreadcrumbItem>
          <BreadcrumbSeparator />
          <BreadcrumbItem>
            <BreadcrumbPage>Notas</BreadcrumbPage>
          </BreadcrumbItem>
        </BreadcrumbList>
      </Breadcrumb>
      <DropdownMenu>
        <DropdownMenuTrigger aria-label="Tu cuenta">
          <Avatar>
            <AvatarFallback>AG</AvatarFallback>
          </Avatar>
        </DropdownMenuTrigger>
        <DropdownMenuContent>
          <DropdownMenuItem>Salir</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <Sheet>
        <SheetTrigger aria-label="Abrir el menú">≡</SheetTrigger>
        <SheetContent closeLabel="Cerrar">
          <SheetTitle>Starter</SheetTitle>
        </SheetContent>
      </Sheet>
      <Separator />
      <Textarea aria-label="Texto" />
      <PageMessage size="region" title="No encuentro esa nota">
        Puede que se haya borrado.
      </PageMessage>
    </div>,
  );

  for (const slot of [
    "brand-symbol",
    "nav-list",
    "breadcrumb",
    "breadcrumb-page",
    "avatar",
    "separator",
    "textarea",
  ]) {
    expect(html, slot).toContain(`data-slot="${slot}"`);
  }
  // The kit holds no copy: every name a screen reader hears came in as a prop.
  expect(html).toContain('aria-label="Ruta"');
  expect(html).toContain('aria-current="page"');
  // A region message does not open a second <main> inside the shell.
  expect(html).not.toContain("<main");
  // Closed overlays render only their trigger.
  expect(html).not.toContain("Salir");
  expect(html).not.toContain("Cerrar");
  // The star takes its colour from a variable, through the style prop (allowed by the CSP).
  expect(html).toContain("fill:var(--rh-star, currentColor)");
});

test("controls added for the shell follow the brand's sizes and roles", () => {
  expect(navLinkVariants()).toContain("min-h-hit");
  expect(renderToStaticMarkup(<Textarea />)).toContain("text-base");
  expect(renderToStaticMarkup(<Textarea />)).toContain("border-border-strong");
});

test("the upload controls render without a browser and carry their names as props", () => {
  const html = renderToStaticMarkup(
    <>
      <FileDrop
        id="f"
        label="Arrastra un archivo"
        hint="Hasta 10 MB"
        buttonLabel="Elegir"
        onFiles={() => {}}
      />
      <Progress label="Subiendo" value={40} />
    </>,
  );
  expect(html).toContain('data-slot="file-drop"');
  expect(html).toContain('type="file"');
  expect(html).toContain('for="f"');
  expect(html).toContain('aria-describedby="f-hint"');
  expect(html).toContain('<progress data-slot="progress" aria-label="Subiendo"');
  expect(html).toContain('value="40"');
  // No inline style: the security policy allows none.
  expect(html).not.toContain("style=");
});

test("a list draws its rows, and keeps them when the next page fails", () => {
  const texts = {
    loading: "Loading",
    loadError: "No list",
    moreError: "No more",
    retry: "Again",
    loadMore: "More",
    loadingMore: "Loading more",
  };
  const query = {
    data: ["Ana", "Bea"],
    isPending: false,
    isError: false,
    isFetching: false,
    isFetchNextPageError: false,
    isFetchingNextPage: false,
    hasNextPage: true,
    refetch: () => {},
    fetchNextPage: () => {},
  };
  const draw = (changes: Partial<typeof query> & { data?: string[] | undefined }) =>
    renderToStaticMarkup(
      <PagedList label="People" query={{ ...query, ...changes }} error="Why" texts={texts} empty="Nobody">
        {(name) => <li key={name}>{name}</li>}
      </PagedList>,
    );
  expect(draw({})).toContain("<li>Ana</li><li>Bea</li>");
  expect(draw({})).toContain("More</button>");
  expect(draw({ data: [], hasNextPage: false })).toContain("Nobody");
  const failed = draw({ isError: true, isFetchNextPageError: true });
  expect(failed).toContain("<li>Bea</li>");
  expect(failed).toContain("No more");
  expect(failed).not.toContain("No list");
});

test("a native select is the brand's control around the system's menu", () => {
  const html = renderToStaticMarkup(
    <NativeSelect aria-label="Order" defaultValue="b">
      <option value="a">A</option>
      <option value="b">B</option>
    </NativeSelect>,
  );
  expect(html).toContain('<option value="b" selected="">B</option>');
  expect(html).toContain("border-border-strong");
});
