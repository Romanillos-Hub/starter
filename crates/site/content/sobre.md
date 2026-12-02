---
title: Sobre esta web
description: Qué hace esta web por dentro y dónde se cambia cada parte.
---
Esta web es el punto de partida de un proyecto de RomanillosHub. Antes de contar aquí quién está detrás, te enseño lo que ya funciona, y dónde se cambia cada parte.

## Páginas que cualquiera puede encontrar

Cada página llega como HTML desde el servidor, sin esperar a JavaScript, así que la leen Google, Bing, las vistas previas de las redes y los agentes de IA. Cada página es un archivo Markdown en `crates/site/content/` con su título y su descripción, que es lo que se ve en un buscador.

- [El mapa del sitio](/sitemap.xml), para los buscadores.
- [El índice para agentes de IA](/llms.txt), con [la copia en Markdown](/sobre.md) de cada página.
- [Las reglas para los rastreadores](/robots.txt).

## Escribirme sin pelearte con un captcha

[El formulario de contacto](/contacto) funciona sin JavaScript y sin servicios de terceros. Para frenar a los bots uso un campo oculto y compruebo cuánto tardas en enviarlo. El mensaje llega por correo a la dirección de `CONTACT_TO`. Mientras desarrollas, llega a Mailpit.

## Accesible y en claro u oscuro

Puedes moverte con el teclado (la primera tecla Tab lleva al contenido), los colores salen de la marca con contraste suficiente, y el tema sigue el de tu dispositivo. Cada página pasa una revisión automática de accesibilidad en los dos temas.

## Entrar a la app

Arriba está «Entrar». Lleva a la app, en su propio dominio, donde se trabaja con una cuenta: notas de ejemplo, idioma, tema y cerrar sesión. La app nunca aparece en los buscadores.

## Para quien la mantiene

Lo explican las skills del hub: `hub-backend` (el servidor y esta web, `references/public-site.md`), `hub-frontend` (la app y los estilos), `hub-brand` (la marca) y `hub-devops` (publicar con `just ship`).

Cuando el proyecto tenga su contenido, cambia este texto por quién eres y qué haces.
