//! The site's content: who it belongs to and its pages. THE FILE A PROJECT
//! EDITS (with `site/content/*.md` and `site/templates/` at the project root).
//!
//! Every page is a Markdown file with a short front matter:
//!
//! ```text
//! ---
//! title: Privacidad
//! description: Qué datos recojo, para qué y cuánto tiempo los guardo.
//! ---
//! Texto en Markdown...
//! ```
//!
//! From one list, [`PAGES`], come the routes, the navigation, `sitemap.xml`,
//! `llms.txt` and the Markdown copy of each page (`/<slug>.md`) that AI
//! agents read. The files are compiled into the binary, so a page that does
//! not parse fails the tests, not production.
//!
//! The Markdown is trusted (it comes from the repository) and may contain
//! HTML. Content written by people through a form must never come this way.
use pulldown_cmark::{Options, Parser, html};

/// The organisation, for titles, the footer and the JSON-LD in every page.
pub const SITE_NAME: &str = "Starter";
pub const SITE_DESCRIPTION: &str =
    "La plantilla de RomanillosHub: una web pública y una app en el mismo servidor.";
/// `og:locale`, and `<html lang>` takes its language part.
pub const SITE_LOCALE: &str = "es_ES";

/// Where a page is listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The home page (`/`), rendered with `templates/home.html`.
    Home,
    /// In the header menu.
    Menu,
    /// In the footer (legal pages).
    Footer,
}

pub struct Source {
    /// The URL path without slashes; empty for the home page.
    pub slug: &'static str,
    pub place: Place,
    pub markdown: &'static str,
}

/// Order matters: it is the order of the menu, the footer and the sitemap.
pub const PAGES: &[Source] = &[
    Source {
        slug: "",
        place: Place::Home,
        markdown: include_str!("../../../../site/content/inicio.md"),
    },
    Source {
        slug: "sobre",
        place: Place::Menu,
        markdown: include_str!("../../../../site/content/sobre.md"),
    },
    Source {
        slug: "aviso-legal",
        place: Place::Footer,
        markdown: include_str!("../../../../site/content/aviso-legal.md"),
    },
    Source {
        slug: "privacidad",
        place: Place::Footer,
        markdown: include_str!("../../../../site/content/privacidad.md"),
    },
    Source {
        slug: "cookies",
        place: Place::Footer,
        markdown: include_str!("../../../../site/content/cookies.md"),
    },
    Source {
        slug: "accesibilidad",
        place: Place::Footer,
        markdown: include_str!("../../../../site/content/accesibilidad.md"),
    },
];

/// A page ready to serve.
#[derive(Debug, Clone)]
pub struct Page {
    pub slug: &'static str,
    pub place: Place,
    pub title: String,
    pub description: String,
    /// The body as written, without the front matter: the `.md` copy.
    pub markdown: String,
    /// The body as HTML, for the templates.
    pub html: String,
}

impl Page {
    /// `/` or `/<slug>`.
    pub fn path(&self) -> String {
        format!("/{}", self.slug)
    }
    /// `/index.md` for the home page, `/<slug>.md` otherwise.
    pub fn markdown_path(&self) -> String {
        if self.slug.is_empty() {
            "/index.md".into()
        } else {
            format!("/{}.md", self.slug)
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("content page '/{slug}': {problem}")]
pub struct ContentError {
    pub slug: &'static str,
    pub problem: String,
}

/// Parse every page. Called once at start.
pub fn load(sources: &[Source]) -> Result<Vec<Page>, ContentError> {
    sources.iter().map(parse).collect()
}

fn parse(source: &Source) -> Result<Page, ContentError> {
    let fail = |problem: &str| ContentError {
        slug: source.slug,
        problem: problem.to_owned(),
    };
    let text = source.markdown.replace("\r\n", "\n");
    let rest = text
        .strip_prefix("---\n")
        .ok_or_else(|| fail("must start with a '---' front matter line"))?;
    let (front, body) = rest
        .split_once("\n---\n")
        .ok_or_else(|| fail("front matter has no closing '---' line"))?;
    let mut title = None;
    let mut description = None;
    for line in front.lines().filter(|l| !l.trim().is_empty()) {
        let (key, value) = line
            .split_once(':')
            .ok_or_else(|| fail("front matter lines are 'key: value'"))?;
        let value = value.trim().to_owned();
        match key.trim() {
            "title" => title = Some(value),
            "description" => description = Some(value),
            other => return Err(fail(&format!("unknown front matter key '{other}'"))),
        }
    }
    let title = title
        .filter(|t| !t.is_empty())
        .ok_or_else(|| fail("title is required"))?;
    let description = description
        .filter(|d| !d.is_empty())
        .ok_or_else(|| fail("description is required (search results show it)"))?;
    let markdown = body.trim().to_owned();
    let mut html_body = String::new();
    html::push_html(
        &mut html_body,
        Parser::new_ext(
            &markdown,
            Options::ENABLE_TABLES | Options::ENABLE_HEADING_ATTRIBUTES,
        ),
    );
    Ok(Page {
        slug: source.slug,
        place: source.place,
        title,
        description,
        markdown,
        html: html_body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_of_the_site_parses() {
        let pages = load(PAGES).expect("content");
        assert_eq!(pages.iter().filter(|p| p.place == Place::Home).count(), 1);
        let mut slugs: Vec<_> = pages.iter().map(|p| p.slug).collect();
        slugs.dedup();
        assert_eq!(slugs.len(), pages.len(), "slugs must be unique");
    }

    #[test]
    fn front_matter_is_required_and_checked() {
        let bad = |markdown: &'static str| {
            load(&[Source {
                slug: "x",
                place: Place::Menu,
                markdown,
            }])
            .unwrap_err()
            .problem
        };
        assert!(bad("# Sin cabecera").contains("front matter"));
        assert!(bad("---\ntitle: T\n---\nx").contains("description"));
        assert!(bad("---\ntitle: T\ndescription: D\nautor: A\n---\nx").contains("autor"));
    }

    #[test]
    fn markdown_becomes_html_and_keeps_its_source() {
        let page = &load(&[Source {
            slug: "x",
            place: Place::Menu,
            markdown: "---\ntitle: T\ndescription: D\n---\n\n## Hola\n\nTexto *suave*.\n",
        }])
        .unwrap()[0];
        assert_eq!(page.markdown, "## Hola\n\nTexto *suave*.");
        assert!(page.html.contains("<h2>Hola</h2>"));
        assert!(page.html.contains("<em>suave</em>"));
    }
}
