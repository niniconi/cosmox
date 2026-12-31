use actix_web::{HttpResponse, Responder, get};

/// Serve the hand-written OpenAPI YAML spec file
#[get("/openapi.yaml")]
pub async fn openapi_yaml() -> impl Responder {
    match std::fs::read_to_string("docs/openapi.yaml") {
        Ok(content) => HttpResponse::Ok()
            .content_type("text/yaml; charset=utf-8")
            .body(content),
        Err(_) => HttpResponse::NotFound()
            .content_type("text/plain; charset=utf-8")
            .body("OpenAPI spec file not found"),
    }
}

/// Render Scalar API documentation UI
#[get("/docs")]
pub async fn scalar_docs() -> impl Responder {
    HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .body(DOCS_HTML)
}

const DOCS_HTML: &str = r#"<!DOCTYPE html>
<html>
<head>
    <title>Cosmox API Documentation</title>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <style>
        body { margin: 0; padding: 0; }
    </style>
</head>
<body>
    <script id="api-reference"></script>
    <script>
        const docsBase = new URL(
            window.location.pathname.replace(/\/docs\/?$/, '/'),
            window.location.origin,
        );
        const apiReference = document.getElementById('api-reference');
        apiReference.dataset.url = new URL('openapi.yaml', docsBase).href;
        apiReference.dataset.configuration = JSON.stringify({
            servers: [{ url: new URL('../', docsBase).href }],
        });
    </script>
    <script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference"></script>
</body>
</html>"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docs_page_resolves_urls_from_current_location() {
        assert!(DOCS_HTML.contains("window.location.pathname"));
        assert!(DOCS_HTML.contains("new URL('openapi.yaml', docsBase)"));
        assert!(DOCS_HTML.contains("new URL('../', docsBase)"));
        assert!(!DOCS_HTML.contains("/api/openapi.yaml"));
    }
}
